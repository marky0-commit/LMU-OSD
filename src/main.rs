#![windows_subsystem = "windows"]

// LMU-OSD. Mapping layout (LMU 1.4.2 x64 SDK, cross-checked vs
// kerb + lmu-shared-memory): LMU_Data = 324_820 B, telemetry @128_464, vehicle 1_888 B.
use std::{
    collections::VecDeque,
    mem::offset_of,
    sync::{
        atomic::{AtomicI32, AtomicIsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2, ViewportBuilder,
    ViewportCommand,
};
use lmu_osd::{load_config, save_config, Config, BASE_SIZE, SCALES};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::UpdateWindow,
        System::{
            Memory::{
                MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, MEMORY_MAPPED_VIEW_ADDRESS,
                FILE_MAP_READ, FILE_MAP_WRITE,
            },
            Threading::{AttachThreadInput, GetCurrentThreadId, OpenEventW, SetEvent, EVENT_MODIFY_STATE},
        },
        UI::Shell::{Shell_NotifyIconW, NOTIFYICONDATAW, NIM_ADD, NIM_DELETE, NIF_ICON, NIF_MESSAGE, NIF_TIP},
        UI::WindowsAndMessaging::{
            AppendMenuW, BringWindowToTop, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
            DestroyWindow, EnumWindows, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowTextW,
            GetWindowThreadProcessId, IsIconic, IsWindow, LoadIconW, PostMessageW, RegisterClassW, SetForegroundWindow,
            SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenuEx,
            IDI_APPLICATION, GWL_EXSTYLE, HICON, HWND_TOPMOST, LWA_ALPHA, MF_STRING, SWP_FRAMECHANGED, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE,
            SWP_NOZORDER, SW_RESTORE, SW_SHOWNA, SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_CONTEXTMENU,
            WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_USER, WS_EX_LAYERED, WS_EX_TOPMOST, WS_EX_TOOLWINDOW, WS_POPUP, WNDCLASSW,
        },
    },
};

const MAPPING_NAME: &[u16] = &[b'L' as u16, b'M' as u16, b'U' as u16, b'_' as u16, b'D' as u16, b'a' as u16, b't' as u16, b'a' as u16, 0];
const LOCK_NAME: &[u16] = &[b'L' as u16, b'M' as u16, b'U' as u16, b'_' as u16, b'S' as u16, b'h' as u16, b'a' as u16, b'r' as u16, b'e' as u16, b'd' as u16, b'M' as u16, b'e' as u16, b'm' as u16, b'o' as u16, b'r' as u16, b'y' as u16, b'L' as u16, b'o' as u16, b'c' as u16, b'k' as u16, b'D' as u16, b'a' as u16, b't' as u16, b'a' as u16, 0];
const LOCK_EVENT: &[u16] = &[b'L' as u16, b'M' as u16, b'U' as u16, b'_' as u16, b'S' as u16, b'h' as u16, b'a' as u16, b'r' as u16, b'e' as u16, b'd' as u16, b'M' as u16, b'e' as u16, b'm' as u16, b'o' as u16, b'r' as u16, b'y' as u16, b'L' as u16, b'o' as u16, b'c' as u16, b'k' as u16, b'E' as u16, b'v' as u16, b'e' as u16, b'n' as u16, b't' as u16, 0];

const MAPPING_SIZE: usize = 324_820;
const TELEMETRY_OFFSET: usize = 128_464; // active u8, player_index u8, player_present u8, pad u8
const VEHICLE_SIZE: usize = 1_888;
const MAX_VEHICLES: usize = 104;
const HISTORY: usize = 300; // ~5 s @ 60 Hz
const WHEEL_PX: usize = 128;
const WHEEL_RGBA: &[u8] = include_bytes!("../assets/wheel.rgba"); // grey bg keyed transparent
const _: () = assert!(WHEEL_RGBA.len() == WHEEL_PX * WHEEL_PX * 4);
const LOGO_PX: usize = 128;
const LOGO_RGBA: &[u8] = include_bytes!("../assets/logo.rgba"); // white glyph on transparent, shape = alpha
const LOGO_ICO: &[u8] = include_bytes!("../assets/logo.ico"); // PNG-compressed icon (dark rounded square + glyph) for tray
const _: () = assert!(LOGO_RGBA.len() == LOGO_PX * LOGO_PX * 4);
const WHEEL_MAX: usize = 1024; // custom wheel.bmp reject above this (fallback = embedded)

/// Files beside the exe (portable, like the config).
fn exe_adjacent(name: &str) -> std::path::PathBuf {
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        return dir.join(name);
    }
    std::path::PathBuf::from(name)
}
fn wheel_path() -> std::path::PathBuf {
    exe_adjacent("wheel.bmp")
}
fn bg_path() -> std::path::PathBuf {
    exe_adjacent("bg.bmp")
}

fn embedded_wheel() -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([WHEEL_PX, WHEEL_PX], WHEEL_RGBA)
}

fn load_wheel_bmp(path: &std::path::Path) -> Option<egui::ColorImage> {
    let data = std::fs::read(path).ok()?;
    let ([w, h], pixels) = parse_bmp_square(&data)?;
    Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &pixels))
}

/// Decode a 24/32-bit BMP (BI_RGB, or BI_BITFIELDS with standard BGRA masks) to
/// top-down RGBA. None on anything unsupported/oversized (>max_dim either side,
/// or >max_pixels total).
fn decode_bmp(d: &[u8], max_dim: usize, max_pixels: usize) -> Option<(usize, usize, Vec<u8>)> {
    let u16le = |o: usize| -> Option<u16> { Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?)) };
    let u32le = |o: usize| -> Option<u32> { Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?)) };
    let i32le = |o: usize| -> Option<i32> { Some(i32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?)) };
    if d.len() < 54 || d.get(0..2)? != b"BM" {
        return None;
    }
    let offset = u32le(10)? as usize;
    let header_size = u32le(14)?;
    if header_size < 40 {
        return None; // need BITMAPINFOHEADER+
    }
    let compression = u32le(30)?;
    let (w_i, h_i) = (i32le(18)?, i32le(22)?);
    let bpp = u16le(28)?;
    if w_i <= 0 || h_i == 0 || (bpp != 24 && bpp != 32) {
        return None;
    }
    match compression {
        0 => {} // BI_RGB
        3 if bpp == 32 => {
            // BI_BITFIELDS (many editors/V5): same uncompressed BGRA bytes, masks declare
            // the layout. Masks sit at file offset 54 (V4/V5 fields, or right after a
            // 40-byte header). Accept only the standard BGRA masks, else fallback.
            if offset < 66
                || u32le(54)? != 0x00FF_0000
                || u32le(58)? != 0x0000_FF00
                || u32le(62)? != 0x0000_00FF
                || (header_size >= 108 && u32le(66)? != 0xFF00_0000)
            {
                return None;
            }
        }
        _ => return None,
    }
    let (w, h) = (w_i as usize, h_i.unsigned_abs() as usize);
    if w > max_dim || h > max_dim || w.saturating_mul(h) > max_pixels {
        return None;
    }
    let bpp_bytes = (bpp / 8) as usize;
    let stride = (w * bpp as usize).div_ceil(32) * 4;
    if offset.checked_add(stride.checked_mul(h)?)? > d.len() {
        return None;
    }
    let top_down = h_i < 0;
    let mut out = vec![0u8; w * h * 4];
    for oy in 0..h {
        let row = offset + (if top_down { oy } else { h - 1 - oy }) * stride;
        for ox in 0..w {
            let p = row + ox * bpp_bytes;
            let i = (oy * w + ox) * 4;
            out[i] = d[p + 2]; // R
            out[i + 1] = d[p + 1]; // G
            out[i + 2] = d[p]; // B
            out[i + 3] = if bpp_bytes == 4 { d[p + 3] } else { 255 };
        }
    }
    // some encoders leave the 4th byte 0 = unused; all-zero alpha means opaque, not invisible
    if out.iter().skip(3).step_by(4).all(|&a| a == 0) {
        for a in out.iter_mut().skip(3).step_by(4) {
            *a = 255;
        }
    }
    Some((w, h, out))
}

/// Wheel: decode then center-crop to a square (never stretch).
fn parse_bmp_square(d: &[u8]) -> Option<([usize; 2], Vec<u8>)> {
    let (w, h, px) = decode_bmp(d, WHEEL_MAX, WHEEL_MAX * WHEEL_MAX)?;
    let side = w.min(h);
    let (x0, y0) = ((w - side) / 2, (h - side) / 2);
    let mut out = vec![0u8; side * side * 4];
    for oy in 0..side {
        let s = ((y0 + oy) * w + x0) * 4;
        out[oy * side * 4..(oy + 1) * side * 4].copy_from_slice(&px[s..s + side * 4]);
    }
    Some(([side, side], out))
}

const BG_MAX_DIM: usize = 4096;
const BG_MAX_PIXELS: usize = 2_097_152; // ~2048x1024 / 1080p-class wallpapers, phone photos rejected

fn load_bg_bmp(path: &std::path::Path) -> Option<egui::ColorImage> {
    let data = std::fs::read(path).ok()?;
    let (w, h, px) = decode_bmp(&data, BG_MAX_DIM, BG_MAX_PIXELS)?;
    let (size, pixels) = cover_crop(w, h, &px);
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &pixels))
}

/// Cover-crop to pill aspect 43:10 (430x100). Top-anchored vertical (upper
/// focal: faces/top kept), centered horizontal. Never stretches; aspect error
/// <1px from integer rounding.
fn cover_crop(w: usize, h: usize, px: &[u8]) -> ([usize; 2], Vec<u8>) {
    let (vw, vh, x0) = if w * 10 > h * 43 {
        let vw = ((h * 43 + 5) / 10).clamp(1, w);
        (vw, h, (w - vw) / 2)
    } else {
        (w, ((w * 10 + 21) / 43).clamp(1, h), 0)
    };
    let mut out = vec![0u8; vw * vh * 4];
    for oy in 0..vh {
        let s = (oy * w + x0) * 4;
        out[oy * vw * 4..(oy + 1) * vw * 4].copy_from_slice(&px[s..s + vw * 4]);
    }
    ([vw, vh], out)
}

/// Player vehicle: only the fields the overlay reads, with opaque padding for the rest.
/// abs_active @746 = ABS actively modulating now; ABS assist setting is @756.
#[repr(C, packed(4))]
#[derive(Clone, Copy)]
struct Vehicle {
    _unused0: [u8; 12],       // 0..12 (id, delta_time)
    elapsed: f64,             // 12: game time, trace x-axis
    _unused1: [u8; 164],      // 20..184 (lap, names, pos)
    local_vel: [f64; 3],      // 184
    _unused2: [u8; 144],      // 208..352 (accel, ori, rot)
    gear: i32,                // 352: -1 R, 0 N, 1.. forward
    engine_rpm: f64,          // 356: mEngineRPM
    _unused3: [u8; 24],       // 364..388 (temps, clutch_rpm)
    unfiltered_throttle: f64, // 388
    unfiltered_brake: f64,    // 396
    _unused4: [u8; 8],        // 404..412 (unfiltered steering)
    unfiltered_clutch: f64,   // 412: torn-read sanity check only
    _unused5: [u8; 16],       // 420..436 (filtered throttle, brake)
    filtered_steering: f64,   // 436
    _unused6a: [u8; 88],      // 444..532 (filtered clutch, shaft torque, wheels)
    engine_max_rpm: f64,      // 532: rF2 mEngineMaxRPM
    _unused6b: [u8; 206],     // 540..746
    abs_active: u8,           // 746
    _unused7: [u8; 1_141],    // 747..1888
}

const _: () = assert!(offset_of!(Vehicle, elapsed) == 12);
const _: () = assert!(offset_of!(Vehicle, local_vel) == 184);
const _: () = assert!(offset_of!(Vehicle, gear) == 352);
const _: () = assert!(offset_of!(Vehicle, engine_rpm) == 356);
const _: () = assert!(offset_of!(Vehicle, unfiltered_throttle) == 388);
const _: () = assert!(offset_of!(Vehicle, unfiltered_brake) == 396);
const _: () = assert!(offset_of!(Vehicle, unfiltered_clutch) == 412);
const _: () = assert!(offset_of!(Vehicle, filtered_steering) == 436);
const _: () = assert!(offset_of!(Vehicle, engine_max_rpm) == 532);
const _: () = assert!(offset_of!(Vehicle, abs_active) == 746);
const _: () = assert!(std::mem::size_of::<Vehicle>() == VEHICLE_SIZE);

#[derive(Clone, Copy, Default)]
struct Sample {
    throttle: f32,
    brake: f32,
    steering: f32,
    abs_active: bool,
    gear: i32,
    speed_kph: f32,
    rpm: f32,
    max_rpm: f32, // sanitized telemetry max RPM; 0 = missing/invalid (learned fallback)
    elapsed_bits: u64,
    t: f32, // game elapsed seconds, trace x-axis
}

#[derive(Default)]
struct Shared {
    history: VecDeque<Sample>,
    latest: Option<Sample>,
    connected: bool,
    learned_peak_rpm: f32, // max RPM seen just before a forward upshift; 0 = none yet
}

fn pedal(v: f64) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) as f32 } else { 0.0 }
}
fn steer(v: f64) -> f32 {
    if v.is_finite() { v.clamp(-1.0, 1.0) as f32 } else { 0.0 }
}

// ---------- shared-memory reader ----------

struct Mapping {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    lock_view: MEMORY_MAPPED_VIEW_ADDRESS,
    lock_event: HANDLE,
    handle: HANDLE,
    lock_handle: HANDLE,
}

impl Mapping {
    fn open() -> Option<Self> {
        // SAFETY: null checked; Drop closes/unmaps.
        unsafe {
            let handle = OpenFileMappingW(FILE_MAP_READ, 0, MAPPING_NAME.as_ptr());
            if handle.is_null() {
                return None;
            }
            let none_view = MEMORY_MAPPED_VIEW_ADDRESS { Value: std::ptr::null_mut() };
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, MAPPING_SIZE);
            if view.Value.is_null() {
                CloseHandle(handle);
                return None;
            }
            let lock_handle = OpenFileMappingW(FILE_MAP_WRITE, 0, LOCK_NAME.as_ptr());
            let lock_view = if lock_handle.is_null() {
                none_view
            } else {
                let v = MapViewOfFile(lock_handle, FILE_MAP_WRITE, 0, 0, 8);
                if v.Value.is_null() {
                    CloseHandle(lock_handle);
                    none_view
                } else {
                    v
                }
            };
            let lock_event = OpenEventW(EVENT_MODIFY_STATE, 0, LOCK_EVENT.as_ptr());
            Some(Self {
                view,
                lock_view,
                lock_event,
                handle,
                lock_handle: if lock_view.Value.is_null() { std::ptr::null_mut() } else { lock_handle },
            })
        }
    }

    fn try_open_lock(&mut self) {
        if !self.lock_view.Value.is_null() {
            return;
        }
        // SAFETY: same null checks/handles as open(); adopted only on success.
        unsafe {
            let h = OpenFileMappingW(FILE_MAP_WRITE, 0, LOCK_NAME.as_ptr());
            if h.is_null() {
                return;
            }
            let v = MapViewOfFile(h, FILE_MAP_WRITE, 0, 0, 8);
            if v.Value.is_null() {
                CloseHandle(h);
                return;
            }
            self.lock_handle = h;
            self.lock_view = v;
            if self.lock_event.is_null() {
                self.lock_event = OpenEventW(EVENT_MODIFY_STATE, 0, LOCK_EVENT.as_ptr());
            }
        }
    }

    fn source_alive(&self) -> bool {
        // ApplicationState.window_handle @72; 0 = not published yet, treat as alive.
        let w = unsafe { self.view.Value.cast::<u8>().add(72).cast::<u64>().read_unaligned() };
        w == 0 || unsafe { IsWindow(w as HWND) != 0 }
    }

    /// Copy player vehicle under SDK spin-lock (waiters @+0, busy @+4).
    /// If lock mapping is missing, read unlocked; reader retries opening it each poll.
    fn read_player(&self) -> Option<Vehicle> {
        unsafe {
            let base = self.view.Value.cast::<u8>();
            let (waiters, busy) = if self.lock_view.Value.is_null() {
                (None, None)
            } else {
                (
                    Some(&*self.lock_view.Value.cast::<AtomicI32>()),
                    Some(&*self.lock_view.Value.cast::<u8>().add(4).cast::<AtomicI32>()),
                )
            };
            let mut locked = false;
            if let Some(busy) = &busy {
                for _ in 0..5000 {
                    if busy.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                        locked = true;
                        break;
                    }
                    std::hint::spin_loop();
                }
                if !locked {
                    return None;
                }
            }
            let active = *base.add(TELEMETRY_OFFSET) as usize;
            let idx = *base.add(TELEMETRY_OFFSET + 1) as usize;
            let present = *base.add(TELEMETRY_OFFSET + 2);
            let out = if present != 0 && idx < active.min(MAX_VEHICLES) {
                Some(
                    base.add(TELEMETRY_OFFSET + 4 + idx * VEHICLE_SIZE)
                        .cast::<Vehicle>()
                        .read_unaligned(),
                )
            } else {
                None
            };
            if locked {
                busy.unwrap().store(0, Ordering::SeqCst);
                if waiters.unwrap().load(Ordering::SeqCst) > 0 && !self.lock_event.is_null() {
                    SetEvent(self.lock_event);
                }
            }
            out
        }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.handle);
            if !self.lock_view.Value.is_null() {
                UnmapViewOfFile(self.lock_view);
                CloseHandle(self.lock_handle);
            }
            if !self.lock_event.is_null() {
                CloseHandle(self.lock_event);
            }
        }
    }
}

fn reader(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    let mut last_elapsed: Option<u64> = None;
    loop {
        let Some(mut map) = Mapping::open() else {
            shared.lock().unwrap().connected = false;
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        let mut ticks = 0u32;
        let mut none_streak = 0u32;
        loop {
            if map.lock_view.Value.is_null() {
                map.try_open_lock(); // LMU may create lock mapping after LMU_Data
            }
            match map.read_player() {
                Some(v) => {
                    let bits = v.elapsed.to_bits();
                    let et = v.elapsed;
                    let lv = v.local_vel;
                    none_streak = 0;
                    // torn-read guard: garbage halves clamp to 0/1 spikes; reject out-of-range samples
                    let (ut, ub, uc, fs, gr) = (v.unfiltered_throttle, v.unfiltered_brake, v.unfiltered_clutch, v.filtered_steering, v.gear);
                    let valid = (-0.1..=1.1).contains(&ut)
                        && (-0.1..=1.1).contains(&ub)
                        && (-0.1..=1.1).contains(&uc)
                        && (-1.1..=1.1).contains(&fs)
                        && (-1..=15).contains(&gr)
                        && et.is_finite() && et >= 0.0;
                    if valid {
                    // shortcut: unfiltered pedals = driver input trace; filtered_* are TC/ABS-applied values.
                    // upgrade: add toggle to trace filtered instead.
                    let s = Sample {
                        throttle: pedal(v.unfiltered_throttle),
                        brake: pedal(v.unfiltered_brake),
                        // normalized filtered steering -1..1 drives wheel rotation; LMU struct has no arm-angle field.
                        steering: steer(v.filtered_steering),
                        abs_active: v.abs_active != 0,
                        gear: v.gear,
                        rpm: if v.engine_rpm.is_finite() { v.engine_rpm.clamp(0.0, 40_000.0) as f32 } else { 0.0 },
                        max_rpm: sane_max_rpm(v.engine_max_rpm),
                        elapsed_bits: bits,
                        t: if et.is_finite() { et as f32 } else { 0.0 },
                        speed_kph: {
                            let m = (lv[0] * lv[0] + lv[1] * lv[1] + lv[2] * lv[2]).sqrt() * 3.6;
                            if m.is_finite() { m.clamp(0.0, 999.0) as f32 } else { 0.0 }
                        },
                    };
                    let mut g = shared.lock().unwrap();
                    let was_connected = g.connected;
                    g.connected = true;
                    if last_elapsed != Some(bits) {
                        if last_elapsed.map(f64::from_bits).is_some_and(|p| et < p) {
                            g.history.clear(); // session restarted: elapsed went backwards
                            g.learned_peak_rpm = 0.0;
                        }
                        let peak = update_learned_peak(g.learned_peak_rpm, g.history.back(), &s);
                        g.learned_peak_rpm = peak;
                        last_elapsed = Some(bits);
                        g.history.push_back(s);
                        if g.history.len() > HISTORY {
                            g.history.pop_front();
                        }
                    }
                    g.latest = Some(s);
                    drop(g);
                    if !was_connected {
                        ctx.request_repaint(); // wake UI (may be window-hidden) on session start
                    }
                    }
                }
                None => {
                    none_streak += 1;
                    if none_streak > 30 {
                        shared.lock().unwrap().connected = false;
                    }
                }
            }
            ticks += 1;
            if ticks.is_multiple_of(60) && !map.source_alive() {
                break;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        {
            let mut g = shared.lock().unwrap();
            g.connected = false;
            g.latest = None;
            g.history.clear();
            g.learned_peak_rpm = 0.0;
        }
        last_elapsed = None;
    }
}

// ---------- overlay UI ----------

const GREEN: Color32 = Color32::from_rgb(46, 204, 113);
const RED: Color32 = Color32::from_rgb(231, 76, 60);
const YELLOW: Color32 = Color32::from_rgb(241, 196, 15);
const TRACK_C: Color32 = Color32::from_rgb(44, 44, 48);
const DIM_C: Color32 = Color32::from_rgb(120, 120, 125);

fn settings_vid() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("settings")
}

/// Catmull-Rom subdivisions for a trace segment: none below 1px horizontal spacing (steady trace),
/// 2 up to 2px, 4 while the session-start trace still spans wide gaps.
fn trace_steps(dx: f32) -> u32 {
    if dx > 2.0 {
        4
    } else if dx > 1.0 {
        2
    } else {
        0
    }
}

/// Adaptive repaint: 30fps only while visible telemetry changes; steady = 15fps.
/// Epsilons ignore sub-pixel/format noise so a parked car settles. RPM included for the shift bar.
fn telemetry_changed(a: &Sample, b: &Sample) -> bool {
    (a.throttle - b.throttle).abs() > 0.002
        || (a.brake - b.brake).abs() > 0.002
        || (a.steering - b.steering).abs() > 0.002
        || a.gear != b.gear
        || (a.speed_kph - b.speed_kph).abs() > 0.05
        || a.abs_active != b.abs_active
        || (a.rpm - b.rpm).abs() > 25.0
        || (a.max_rpm - b.max_rpm).abs() > 0.5
}

struct App {
    shared: Arc<Mutex<Shared>>,
    history_buf: Vec<Sample>, // reused snapshot buffer (no per-frame history Vec alloc)
    last_sample: Option<Sample>,
    last_bits: Option<u64>,
    last_connected: bool,
    wheel: egui::TextureHandle,
    bg_tex: Option<egui::TextureHandle>, // custom bg.bmp texture; None = solid default look
    last_outer: Option<Rect>,
    saved_pos: Option<Pos2>,
    last_save: std::time::Instant,
    hwnd: HWND,
    is_hidden: bool,
    settings: Arc<Mutex<UiSettings>>,
    applied_settings: UiSettings,
    tray_rx: std::sync::mpsc::Receiver<TrayEvent>,
    tray_hwnd: HWND,
    show_settings: bool,
    focus_settings: u8, // frames left to retry foreground on the settings window (0 = settled)
    forced_hidden: bool,
    cfg_mtime: Option<std::time::SystemTime>,
    wheel_mtime: Option<std::time::SystemTime>,
    bg_mtime: Option<std::time::SystemTime>,
    topmost_at: std::time::Instant,
    cfg_check: std::time::Instant,
    applied_pct: u32,
    visible_until: std::time::Instant,
    connected_since: Option<std::time::Instant>,
    last_data_at: std::time::Instant,
}

impl App {
    fn new(shared: Arc<Mutex<Shared>>, wheel: egui::TextureHandle, bg_tex: Option<egui::TextureHandle>, settings: UiSettings, tray_rx: std::sync::mpsc::Receiver<TrayEvent>, tray_hwnd: HWND) -> Self {
        Self {
            shared,
            history_buf: Vec::with_capacity(HISTORY),
            last_sample: None,
            last_bits: None,
            last_connected: false,
            wheel,
            bg_tex,
            settings: Arc::new(Mutex::new(settings)),
            applied_settings: settings,
            tray_rx,
            tray_hwnd,
            show_settings: true, // settings window opens with the overlay
            focus_settings: 15,
            forced_hidden: false,
            last_outer: None,
            saved_pos: None,
            last_save: std::time::Instant::now(),
            hwnd: std::ptr::null_mut(),
            is_hidden: false,
            cfg_mtime: std::fs::metadata(lmu_osd::config_path()).and_then(|m| m.modified()).ok(),
            wheel_mtime: std::fs::metadata(wheel_path()).and_then(|m| m.modified()).ok(),
            bg_mtime: std::fs::metadata(bg_path()).and_then(|m| m.modified()).ok(),
            topmost_at: std::time::Instant::now(),
            cfg_check: std::time::Instant::now(),
            applied_pct: u32::MAX,
            visible_until: std::time::Instant::now() + Duration::from_secs(3),
            connected_since: None,
            last_data_at: std::time::Instant::now(),
        }
    }

    fn save_cfg(&mut self) {
        let pos = self.last_outer.map(|r| r.min);
        self.saved_pos = pos;
        let st = *self.settings.lock().unwrap();
        save_config(&Config {
            pos,
            locked: st.locked,
            scale_idx: st.scale_idx,
            autohide: st.autohide,
            opacity: st.opacity_pct,
            bg_dim: st.bg_dim_pct,
            outline: st.outline,
            show_pct: st.show_pct,
            borders: st.borders,
        });
        self.cfg_mtime = std::fs::metadata(lmu_osd::config_path()).and_then(|m| m.modified()).ok();
    }

    /// Explicit quit from tray/settings: save, remove tray icon, exit immediately.
    /// (ViewportCommand::Close waited on another frame; tray clicks must always quit.)
    fn quit(&mut self) -> ! {
        self.save_cfg();
        delete_tray_icon(self.tray_hwnd);
        std::process::exit(0);
    }
}

#[derive(Clone, Copy)]
struct UiSettings {
    locked: bool,
    scale_idx: usize,
    autohide: bool,
    opacity_pct: u32,
    bg_dim_pct: u32,
    outline: bool,
    show_pct: bool,
    borders: bool,
    close_requested: bool,
    quit_requested: bool,
}

#[derive(Clone, Copy)]
enum TrayEvent {
    ToggleShow,
    OpenSettings,
    Quit,
}

static TRAY_TX: std::sync::OnceLock<std::sync::mpsc::Sender<TrayEvent>> = std::sync::OnceLock::new();

/// Bring a window to the foreground even when another app owns the foreground: Win32's foreground
/// lock silently ignores plain `SetForegroundWindow`, which is why tray/settings windows opened
/// inactive and needed a taskbar click.
unsafe fn force_foreground(hwnd: HWND) {
    let fg = GetForegroundWindow();
    let fg_thread = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
    let me = GetCurrentThreadId();
    let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
    BringWindowToTop(hwnd);
    SetForegroundWindow(hwnd);
    if attached {
        AttachThreadInput(me, fg_thread, 0);
    }
}

static SETTINGS_HWND: AtomicIsize = AtomicIsize::new(0);

static PILL_HWND: AtomicIsize = AtomicIsize::new(0);

/// Show Desktop (Win+D) minimizes the pill, and while minimized no redraws are
/// delivered — update() stalls, so tray events queue up unprocessed and the
/// deferred settings window never gets created (hovering the taskbar icon
/// "fixed" it by restoring the window). Tray commands must act here, in the
/// window proc, which always runs: un-minimize, raise topmost (no activate),
/// then UpdateWindow forces a synchronous paint so a frame runs immediately
/// even while LMU occludes the pill (the hover effect, without hovering).
fn kick_pill() {
    let h = PILL_HWND.load(Ordering::Relaxed);
    if h != 0 {
        let hwnd = h as HWND;
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            UpdateWindow(hwnd);
        }
    }
}

/// Settings viewport HWND (egui owns it, so look it up by its unique title).
fn settings_hwnd() -> HWND {
    unsafe extern "system" fn find(hwnd: HWND, _: LPARAM) -> i32 {
        let mut buf = [0u16; 64];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n > 0 {
            let title = String::from_utf16_lossy(&buf[..n as usize]);
            if title == "LMU-OSD Settings" {
                SETTINGS_HWND.store(hwnd as isize, Ordering::Relaxed);
                return 0; // stop enumerating
            }
        }
        1
    }
    SETTINGS_HWND.store(0, Ordering::Relaxed);
    unsafe { EnumWindows(Some(find), 0) };
    SETTINGS_HWND.load(Ordering::Relaxed) as HWND
}

/// Tray popup owner. Must be a *visible* window for SetForegroundWindow to succeed;
/// a hidden/message-only owner lets Windows swallow menu clicks. Created off-screen as a tool window.
unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_USER + 100 {
        let send = |e: TrayEvent| {
            if let Some(tx) = TRAY_TX.get() {
                let _ = tx.send(e);
            }
        };
        match (lparam & 0xffff) as u32 {
            WM_LBUTTONUP => { kick_pill(); send(TrayEvent::ToggleShow) }
            WM_RBUTTONUP | WM_CONTEXTMENU => unsafe {
                let menu = CreatePopupMenu();
                if !menu.is_null() {
                    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
                    AppendMenuW(menu, MF_STRING, 1001, wide("Settings").as_ptr());
                    AppendMenuW(menu, MF_STRING, 1002, wide("Show / Hide").as_ptr());
                    AppendMenuW(menu, MF_STRING, 1003, wide("Quit").as_ptr());
                    let mut pt: POINT = std::mem::zeroed();
                    GetCursorPos(&mut pt);
                    force_foreground(hwnd);
                    let cmd = TrackPopupMenuEx(
                        menu,
                        TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pt.x,
                        pt.y,
                        hwnd,
                        std::ptr::null_mut(),
                    );
                    DestroyMenu(menu);
                    // standard tray-menu pattern: return focus so the next click is not swallowed
                    PostMessageW(hwnd, WM_NULL, 0, 0);
                    match cmd {
                        1001 => {
                            kick_pill();
                            send(TrayEvent::OpenSettings);
                            // show directly from the proc: needs no frame, so it appears
                            // even while the pill is occluded/minimized and update() stalls
                            let sh = settings_hwnd();
                            if !sh.is_null() {
                                ShowWindow(sh, SW_SHOWNOACTIVATE);
                            }
                        }
                        1002 => { kick_pill(); send(TrayEvent::ToggleShow) }
                        1003 => send(TrayEvent::Quit),
                        _ => {}
                    }
                }
            },
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Tray icon from the embedded PNG-compressed ICO (Windows decodes/scales it).
/// Falls back to the generic app icon on failure. Handle leaked for process lifetime.
fn logo_icon() -> HICON {
    let icon = unsafe { CreateIconFromResourceEx(LOGO_ICO.as_ptr(), LOGO_ICO.len() as u32, 1, 0x0003_0000, 32, 32, 0) };
    if icon.is_null() {
        unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) }
    } else {
        icon
    }
}

fn create_tray_window() -> HWND {
    unsafe {
        let class_name: Vec<u16> = "LMU_OSD_Wnd\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: std::ptr::null_mut(),
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW, // no taskbar/alt-tab entry
            class_name.as_ptr(),
            class_name.as_ptr(),
            WS_POPUP,
            -32000,
            -32000,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return hwnd;
        }
        // shown off-screen: SetForegroundWindow only works on visible windows, and the tray
        // popup menu swallows clicks when its owner cannot take foreground
        ShowWindow(hwnd, SW_SHOWNA);
        let mut tip = [0u16; 128];
        for (i, c) in "LMU-OSD".encode_utf16().enumerate() {
            tip[i] = c;
        }
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_USER + 100;
        nid.hIcon = logo_icon();
        nid.szTip = tip;
        Shell_NotifyIconW(NIM_ADD, &nid);
        hwnd
    }
}

fn delete_tray_icon(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        Shell_NotifyIconW(NIM_DELETE, &nid);
        DestroyWindow(hwnd);
    }
}

fn txt(p: &egui::Painter, pos: Pos2, s: &str, size: f32, c: Color32, outline: bool) {
    // one layout, drawn 9x with override colors (was 9 layouts): glyphs from atlas cache, cheap
    let galley = p.layout_no_wrap(s.to_string(), FontId::proportional(size), Color32::WHITE);
    let min = Align2::CENTER_CENTER.anchor_size(pos, galley.size()).min;
    let draw = |off: Vec2, col: Color32| {
        p.add(egui::epaint::TextShape::new(min + off, galley.clone(), Color32::WHITE).with_override_text_color(col));
    };
    if outline {
        let off = (size * 0.04).clamp(1.0, 1.75);
        let oc = Color32::from_black_alpha(185);
        for dx in [-off, 0.0, off] {
            for dy in [-off, 0.0, off] {
                if dx != 0.0 || dy != 0.0 {
                    draw(Vec2::new(dx, dy), oc);
                }
            }
        }
    }
    draw(Vec2::ZERO, c);
}

/// Time-based trace x. `span` = elapsed width of the visible range, so the oldest
/// visible sample maps exactly to the plot left edge (no unused canvas space).
/// Bar top and height: numbers shown = old layout (number row above); hidden = full trace-canvas height.
fn bar_layout(rect: Rect, trace: Rect, show_pct: bool) -> (f32, f32) {
    if show_pct {
        let top = rect.min.y + rect.height() * 0.18;
        (top, trace.max.y - top)
    } else {
        (trace.min.y, trace.max.y - trace.min.y)
    }
}

const BAR_CAP_H: f32 = 4.0;

/// Three stacked segments (top cap, main body, bottom cap) with show-through gaps between them.
/// Edges snap to physical pixels so the gap is exactly 1 physical row at any DPI; cap 4px logical
/// (= 5 physical at 125%) leaves 2-3px of fill inside the 1px segment border.
fn bar_parts(bar_top: f32, bar_h: f32, ppp: f32) -> [(f32, f32); 3] {
    let top_px = (bar_top * ppp).round();
    let bot_px = ((bar_top + bar_h) * ppp).round();
    let cap_px = (BAR_CAP_H * ppp).round().max(1.0);
    let gap_px = 1.0;
    let body_px = (bot_px - top_px - 2.0 * (cap_px + gap_px)).max(0.0);
    let inv = 1.0 / ppp;
    [
        (top_px * inv, cap_px * inv),
        ((top_px + cap_px + gap_px) * inv, body_px * inv),
        ((bot_px - cap_px) * inv, cap_px * inv),
    ]
}

/// Cap indicators: top lights when pedal is full (rounded 100% = raw >= 99.5%),
/// bottom lights when pedal is used (rounded >= 1% = raw >= 0.5%).
fn bar_caps(v: f32) -> (bool, bool) {
    (v >= 0.995, v >= 0.005)
}

/// Car max RPM from telemetry: finite and plausible (1,000-30,000); else 0 = unknown.
fn sane_max_rpm(v: f64) -> f32 {
    if v.is_finite() && (1_000.0..=30_000.0).contains(&v) { v as f32 } else { 0.0 }
}

/// Learned fallback: record RPM just before each forward-gear upshift; peak = shift RPM.
fn update_learned_peak(peak: f32, prev: Option<&Sample>, cur: &Sample) -> f32 {
    match prev {
        Some(p) if p.gear >= 1 && cur.gear > p.gear && p.rpm > 0.0 => peak.max(p.rpm),
        _ => peak,
    }
}

/// Effective max RPM: telemetry value if valid, else learned shift-RPM peak (0 = no warning yet).
fn effective_max_rpm(car_max: f32, learned_peak: f32) -> f32 {
    if car_max > 0.0 { car_max } else { learned_peak.max(0.0) }
}

/// Warning zone: forward gears only, >= 95% of max RPM; returns RPM bar fill fraction (0..1).
fn shift_fill(connected: bool, gear: i32, rpm: f32, max_rpm: f32) -> Option<f32> {
    if !connected || gear < 1 || max_rpm <= 0.0 || !rpm.is_finite() {
        return None;
    }
    let frac = rpm / max_rpm;
    (frac >= 0.95).then(|| frac.clamp(0.0, 1.0))
}

/// Gear color: R red, N white, forward gears white normally / red in the warning zone.
fn gear_color(connected: bool, gear: i32, warning: bool) -> Color32 {
    if !connected {
        DIM_C
    } else if gear == -1 || (gear >= 1 && warning) {
        RED
    } else {
        Color32::WHITE
    }
}

/// Four 1-physical-px strips outlining `r`, edges snapped outward to the device pixel grid:
/// covers fractional fill edges and stays crisp at 100/125/150% DPI.
fn border_rects(r: Rect, ppp: f32) -> [Rect; 4] {
    let floor = |v: f32| (v * ppp).floor() / ppp;
    let ceil = |v: f32| (v * ppp).ceil() / ppp;
    let (x0, y0, x1, y1) = (floor(r.min.x), floor(r.min.y), ceil(r.max.x), ceil(r.max.y));
    let t = 1.0 / ppp;
    let (w, h) = ((x1 - x0).max(t), (y1 - y0).max(t));
    [
        Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(w, t)),
        Rect::from_min_size(Pos2::new(x0, y1 - t), Vec2::new(w, t)),
        Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(t, h)),
        Rect::from_min_size(Pos2::new(x1 - t, y0), Vec2::new(t, h)),
    ]
}

fn draw_border(p: &egui::Painter, r: Rect, ppp: f32, c: Color32) {
    for s in border_rects(r, ppp) {
        p.rect_filled(s, Rounding::ZERO, c);
    }
}

fn trace_x(t_latest: f32, t: f32, span: f32, plot: Rect) -> f32 {
    let ago = (t_latest - t).max(0.0);
    (plot.max.x - ago / span * plot.width()).clamp(plot.min.x, plot.max.x)
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        delete_tray_icon(self.tray_hwnd);
        self.save_cfg();
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.hwnd.is_null() {
            if let Ok(h) = frame.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    self.hwnd = w.hwnd.get() as HWND;
                    PILL_HWND.store(self.hwnd as isize, Ordering::Relaxed);
                }
            }
        }
        let (latest, connected, learned_peak) = {
            let g = self.shared.lock().unwrap();
            self.history_buf.clear();
            self.history_buf.extend(g.history.iter().copied());
            (g.latest, g.connected, g.learned_peak_rpm)
        };
        let st = *self.settings.lock().unwrap();
        while let Ok(ev) = self.tray_rx.try_recv() {
            match ev {
                TrayEvent::OpenSettings => {
                    self.show_settings = true;
                    self.focus_settings = 15;
                    self.forced_hidden = false;
                    self.visible_until = std::time::Instant::now() + Duration::from_secs(10);
                    ctx.request_repaint(); // apply Focus immediately instead of waiting for the heartbeat
                    ctx.request_repaint_of(settings_vid()); // draw the newly shown settings window
                }
                TrayEvent::ToggleShow => {
                    if self.forced_hidden || self.is_hidden {
                        self.forced_hidden = false;
                        self.visible_until = std::time::Instant::now() + Duration::from_secs(10);
                    } else {
                        self.forced_hidden = true;
                    }
                }
                TrayEvent::Quit => self.quit(),
            }
        }
        let cur_bits = latest.map(|s| s.elapsed_bits);
        let prev_connected = self.last_connected;
        let values_changed = latest.is_some_and(|s| self.last_sample.is_none_or(|p| telemetry_changed(&p, &s)));
        self.last_sample = latest;
        if cur_bits.is_some() && cur_bits != self.last_bits {
            self.last_data_at = std::time::Instant::now();
        }
        self.last_bits = cur_bits;
        self.last_connected = connected;
        // live-reload config (checked 1/s) and window opacity happen before the hide check
        if self.cfg_check.elapsed() > Duration::from_secs(1) {
            self.cfg_check = std::time::Instant::now();
            let mt = std::fs::metadata(lmu_osd::config_path()).and_then(|m| m.modified()).ok();
            if mt != self.cfg_mtime {
                self.cfg_mtime = mt;
                let c = load_config();
                // only real setting changes refresh grace (own position saves must not keep pill alive)
                let mut st2 = self.settings.lock().unwrap();
                let changed = c.locked != st2.locked
                    || c.scale_idx != st2.scale_idx
                    || c.autohide != st2.autohide
                    || c.opacity != st2.opacity_pct
                    || c.bg_dim != st2.bg_dim_pct
                    || c.outline != st2.outline
                    || c.show_pct != st2.show_pct
                    || c.borders != st2.borders;
                if changed {
                    self.visible_until = std::time::Instant::now() + Duration::from_secs(3);
                    let lock_changed = c.locked != st2.locked;
                    let scale_changed = c.scale_idx != st2.scale_idx;
                    st2.locked = c.locked;
                    st2.autohide = c.autohide;
                    st2.opacity_pct = c.opacity;
                    st2.bg_dim_pct = c.bg_dim;
                    st2.outline = c.outline;
                    st2.show_pct = c.show_pct;
                    st2.borders = c.borders;
                    st2.scale_idx = c.scale_idx;
                    drop(st2);
                    if self.show_settings {
                        ctx.request_repaint_of(settings_vid());
                    }
                    if lock_changed {
                        ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(c.locked));
                    }
                    if scale_changed {
                        let f = SCALES[c.scale_idx];
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(BASE_SIZE[0] * f, BASE_SIZE[1] * f)));
                    }
                }
            }
            // live-reload custom wheel.bmp; missing/corrupt/oversized -> embedded wheel
            let wmt = std::fs::metadata(wheel_path()).and_then(|m| m.modified()).ok();
            if wmt != self.wheel_mtime {
                self.wheel_mtime = wmt;
                let img = load_wheel_bmp(&wheel_path()).unwrap_or_else(embedded_wheel);
                self.wheel = ctx.load_texture("wheel", img, egui::TextureOptions::LINEAR);
            }
            // live-reload custom bg.bmp; missing/corrupt/oversized -> solid default look
            let bmt = std::fs::metadata(bg_path()).and_then(|m| m.modified()).ok();
            if bmt != self.bg_mtime {
                self.bg_mtime = bmt;
                self.bg_tex = load_bg_bmp(&bg_path()).map(|img| ctx.load_texture("bg", img, egui::TextureOptions::LINEAR));
            }
        }
        if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
            self.last_outer = Some(outer);
        }
        let now = std::time::Instant::now();
        let moved = match (self.last_outer, self.saved_pos) {
            (Some(o), Some(s)) => (o.min - s).length() > 1.0,
            (Some(_), None) => true,
            _ => false,
        };
        if moved && now.duration_since(self.last_save) > Duration::from_secs(1) {
            self.last_save = now;
            self.save_cfg();
        }
        if connected && !prev_connected {
            self.connected_since = Some(now);
        }
        if !connected && prev_connected {
            // only real sessions refresh grace; brief menu flaps must not keep pill alive forever
            if self.connected_since.is_some_and(|t| now.duration_since(t) >= Duration::from_secs(2)) {
                self.visible_until = now + Duration::from_secs(3);
            }
            self.connected_since = None;
        }
        // auto-hide by drawing nothing: window never moves, so it always reappears next frame on track.
        let stale = now.duration_since(self.last_data_at) > Duration::from_secs(3);
        let desired_hidden = self.forced_hidden
            || (st.autohide && !self.show_settings && now > self.visible_until && (!connected || stale));
        // Adaptive fps: 30fps while visible telemetry changes, 15fps when steady; hidden/off-track
        // keeps a slow heartbeat - the reader thread wakes the UI instantly on session start.
        // egui subtracts one predicted frame (~16.7ms) from request_repaint_after, so 83ms targets
        // ~66ms between steady frames (measured 15fps); 33ms lands on the 30fps cap.
        ctx.request_repaint_after(Duration::from_millis(if desired_hidden || !connected {
            500
        } else if values_changed {
            33
        } else {
            83
        }));
        // Window-level opacity (LWA_ALPHA): DWM blends whole window even over fullscreen flip surfaces,
        // where per-pixel egui alpha gets discarded/premultiplied dark. Elements draw opaque underneath.
        // Alpha 0 while hidden: no stale/discarded-alpha frame can show as a black bar over the game.
        if !self.hwnd.is_null() {
            // winit strips WS_EX_LAYERED every frame; re-assert before paint or LWA silently fails.
            // WS_EX_TOPMOST reapplied here too (same strip risk) so the pill keeps its band.
            // Hidden => WS_EX_TOOLWINDOW: no taskbar button / alt-tab entry, tray-only
            // (still running); restored automatically on the hide->show transition.
            unsafe {
                let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                let tool = WS_EX_TOOLWINDOW as isize;
                let mut want = (WS_EX_LAYERED | WS_EX_TOPMOST) as isize;
                if desired_hidden {
                    want |= tool;
                }
                if ex & want != want || (!desired_hidden && ex & tool != 0) {
                    let new_ex = if desired_hidden { ex | want } else { (ex & !tool) | want };
                    SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, new_ex);
                    SetWindowPos(self.hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_FRAMECHANGED);
                    self.applied_pct = u32::MAX;
                }
            }
            let eff_pct = if desired_hidden { 0 } else { st.opacity_pct };
            if eff_pct != self.applied_pct {
                self.applied_pct = eff_pct;
                unsafe { SetLayeredWindowAttributes(self.hwnd, 0, (eff_pct as f32 / 100.0 * 255.0) as u8, LWA_ALPHA); }
            }
            // On (re)show / session start, raise above the game instantly WITHOUT activating:
            // focus/keyboard stay in LMU (no alt-tab needed). One call per transition, not per frame.
            if !desired_hidden && (self.is_hidden || (connected && !prev_connected)) {
                unsafe { SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
            }
            // LMU may re-raise itself after our transition moment (track load finishes later):
            // re-assert topmost throttled while visible so we win the last raise within ~250 ms.
            // Skipped while settings is open so the pill never covers it. NOACTIVATE: focus stays LMU.
            if !desired_hidden && !self.show_settings && self.topmost_at.elapsed() >= Duration::from_millis(250) {
                self.topmost_at = std::time::Instant::now();
                unsafe {
                    // Show Desktop (Win+D) minimizes the pill; topmost alone won't un-minimize it.
                    // Restore it, then hand foreground straight back (LMU keeps the keys).
                    if IsIconic(self.hwnd) != 0 {
                        let prev_fg = GetForegroundWindow();
                        ShowWindow(self.hwnd, SW_RESTORE);
                        if !prev_fg.is_null() && prev_fg != self.hwnd {
                            force_foreground(prev_fg);
                        }
                    }
                    SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
        self.is_hidden = desired_hidden;
        if desired_hidden {
            return;
        }
        let history = &self.history_buf;
        let cur = latest.unwrap_or_default();

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let rect = ui.available_rect_before_wrap();
                let p = ui.painter();

                // outer pill: custom bg image (whole pill) + dim scrim, else solid default.
                // Telemetry below draws opaque over both, so data stays vivid.
                if let Some(bg) = &self.bg_tex {
                    p.image(bg.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    let dim_a = (st.bg_dim_pct as f32 / 100.0 * 255.0) as u8;
                    if dim_a > 0 {
                        p.rect_filled(rect, Rounding::ZERO, Color32::from_black_alpha(dim_a));
                    }
                } else {
                    p.rect_filled(rect, Rounding::ZERO, Color32::from_rgba_unmultiplied(18, 18, 20, 242));
                }
                // no pill stroke: 1px arc stroke tessellates into dotted white dashes (feathering off)

                // minimal: no handle/label. Drag anywhere on pill when unlocked.
                if !st.locked {
                    let (pressed, pos) = ui.input(|i| (i.pointer.button_pressed(egui::PointerButton::Primary), i.pointer.latest_pos()));
                    if pressed && pos.is_some_and(|pos| rect.contains(pos)) {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }

                // layout: trace | B/T vertical bars | gear+speed | wheel icon
                let cy = rect.center().y;
                let ppp = ctx.pixels_per_point();
                let border_c = Color32::from_black_alpha(128);
                let trace = Rect::from_min_max(
                    Pos2::new(rect.min.x + 6.0, rect.min.y + 6.0),
                    Pos2::new(rect.min.x + 6.0 + rect.width() * 0.495, rect.max.y - 6.0),
                );
                // canvas matches bar tracks; semi-dark over bg image, solid otherwise
                let track_c = if self.bg_tex.is_some() { Color32::from_rgba_unmultiplied(44, 44, 48, 128) } else { TRACK_C };
                p.rect_filled(trace, Rounding::ZERO, track_c);
                for f in [0.25f32, 0.5, 0.75] {
                    let y = trace.bottom() - f * trace.height();
                    p.line_segment(
                        [Pos2::new(trace.min.x, y), Pos2::new(trace.max.x, y)],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
                    );
                }
                if history.len() >= 2 {
                    // time-based x from game elapsed: poll/frame jitter no longer warps trace speed
                    let t_latest = history.last().unwrap().t;
                    let window = 5.0f32;
                    // visible range = newest 5 s, normalized to its own span so the oldest point
                    // sits exactly on the left edge (fixed 5 s divisor left a gap when history spanned less)
                    let first = history
                        .partition_point(|s| t_latest - s.t > window)
                        .min(history.len() - 2);
                    let span = (t_latest - history[first].t).clamp(0.5, window);
                    // full width to canvas left/right edges; vertical inset only (half stroke) so extremes stay inside top/bottom borders
                    let plot = Rect::from_min_max(
                        Pos2::new(trace.min.x, trace.min.y + 1.5),
                        Pos2::new(trace.max.x, trace.max.y - 1.5),
                    );
                    let pt = |i: usize, v: f32| {
                        Pos2::new(
                            trace_x(t_latest, history[i].t, span, plot),
                            (plot.bottom() - v.clamp(0.0, 1.0) * plot.height()).clamp(plot.min.y, plot.max.y),
                        )
                    };
                    // 5-point binomial smoothing, draw-only: dampens sample noise, bars/data untouched
                    let last_smooth = history.len() - 1;
                    let smooth = |i: usize, f: fn(&Sample) -> f32| {
                        if i == 0 || i == last_smooth {
                            return f(&history[i]);
                        }
                        let a = f(&history[i.saturating_sub(2)]);
                        let e = f(&history[(i + 2).min(last_smooth)]);
                        (a + 4.0 * f(&history[i - 1]) + 6.0 * f(&history[i]) + 4.0 * f(&history[i + 1]) + e) / 16.0
                    };
                    let tv = |i: usize| smooth(i, |s| s.throttle);
                    let bv = |i: usize| smooth(i, |s| s.brake);
                    // Catmull-Rom curves through smoothed points: one polyline per series, ABS segments overdrawn yellow.
                    // Subdivide only while samples are >1 logical px apart (session start); steady trace is <1px
                    // per sample, so direct segments cut trace geometry ~4x with no visible change.
                    let point = |i: usize, brake: bool| pt(i, if brake { bv(i) } else { tv(i) });
                    let steps_for = |i: usize| {
                        trace_steps((trace_x(t_latest, history[i].t, span, plot) - trace_x(t_latest, history[i - 1].t, span, plot)).abs())
                    };
                    let subdiv = |a: usize, b: usize, brake: bool, steps: u32, out: &mut Vec<Pos2>| {
                        if steps == 0 {
                            out.push(point(b, brake));
                            return;
                        }
                        let p0 = point(a.saturating_sub(1), brake).to_vec2();
                        let p1 = point(a, brake).to_vec2();
                        let p2 = point(b, brake).to_vec2();
                        let p3 = point((b + 1).min(last_smooth), brake).to_vec2();
                        for step in 1..=steps {
                            let t = step as f32 / steps as f32;
                            let t2 = t * t;
                            let t3 = t2 * t;
                            let q = 0.5 * (2.0 * p1 + (p2 - p0) * t + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2 + (p3 + p1 * 3.0 - p0 - p2 * 3.0) * t3);
                            out.push(Pos2::new(q.x.clamp(plot.min.x, plot.max.x), q.y.clamp(plot.min.y, plot.max.y)));
                        }
                    };
                    let n_vis = history.len() - first;
                    let mut thr: Vec<Pos2> = Vec::with_capacity(n_vis);
                    let mut brk: Vec<Pos2> = Vec::with_capacity(n_vis);
                    thr.push(point(first, false));
                    brk.push(point(first, true));
                    for i in (first + 1)..history.len() {
                        let steps = steps_for(i);
                        subdiv(i - 1, i, false, steps, &mut thr);
                        subdiv(i - 1, i, true, steps, &mut brk);
                    }
                    p.add(egui::epaint::Shape::line(thr, Stroke::new(2.5_f32, GREEN)));
                    p.add(egui::epaint::Shape::line(brk, Stroke::new(2.5_f32, RED)));
                    for (i, s) in history.iter().enumerate().skip(first + 1) {
                        if s.abs_active {
                            let steps = steps_for(i);
                            if steps == 0 {
                                p.add(egui::epaint::Shape::line_segment([point(i - 1, true), point(i, true)], Stroke::new(2.5_f32, YELLOW)));
                            } else {
                                let mut pts = Vec::with_capacity(steps as usize);
                                pts.push(point(i - 1, true));
                                subdiv(i - 1, i, true, steps, &mut pts);
                                p.add(egui::epaint::Shape::line(pts, Stroke::new(2.5_f32, YELLOW)));
                            }
                        }
                    }
                } else if !connected {
                    txt(p, trace.center(), "WAITING FOR LMU", rect.height() * 0.11, Color32::from_rgb(150, 150, 155), st.outline);
                }
                if st.borders {
                    draw_border(p, trace, ppp, border_c);
                }
                // vertical bars: brake, throttle — thick and close together; numbers optional (default off)
                let bar_w = rect.height() * 0.18;
                let gap = rect.height() * 0.05;
                let total = 2.0 * bar_w + gap;
                let bx0 = trace.max.x + 6.0;
                let (bar_top, bar_h) = bar_layout(rect, trace, st.show_pct);
                let bars = [
                    (cur.brake, if cur.abs_active { YELLOW } else { RED }),
                    (cur.throttle, GREEN),
                ];
                let parts = bar_parts(bar_top, bar_h, ppp);
                for (i, (v, color)) in bars.iter().enumerate() {
                    let x = bx0 + i as f32 * (bar_w + gap);
                    if st.show_pct {
                        txt(p, Pos2::new(x + bar_w / 2.0, bar_top - rect.height() * 0.09), &format!("{}", (v * 100.0).round() as i32), rect.height() * 0.09, if connected { Color32::WHITE } else { DIM_C }, st.outline);
                    }
                    let seg = |(y, h): (f32, f32), c: Color32| {
                        p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::new(bar_w, h)), Rounding::ZERO, c);
                    };
                    // 3 segments, gaps stay undrawn (show-through): caps are indicators, body is proportional fill
                    let (top_lit, bottom_lit) = bar_caps(*v);
                    seg(parts[0], if top_lit { *color } else { track_c });
                    let (by, bh) = parts[1];
                    seg(parts[1], track_c);
                    let fill_h = *v * bh;
                    if fill_h > 0.5 {
                        seg((by + bh - fill_h, fill_h), *color);
                    }
                    seg(parts[2], if bottom_lit { *color } else { track_c });
                    if st.borders {
                        for (y, h) in parts {
                            draw_border(p, Rect::from_min_size(Pos2::new(x, y), Vec2::new(bar_w, h)), ppp, border_c);
                        }
                    }
                }

                // gear + speed (horizontal, right of bars)
                let top_c = if connected { Color32::WHITE } else { DIM_C };
                let gear_s: String = if !connected {
                    "-".into()
                } else {
                    match cur.gear {
                        -1 => "R".into(),
                        0 => "N".into(),
                        g => g.to_string(),
                    }
                };
                let max_rpm = effective_max_rpm(cur.max_rpm, learned_peak);
                let shift = shift_fill(connected, cur.gear, cur.rpm, max_rpm);
                let gear_c = gear_color(connected, cur.gear, shift.is_some());
                let gear_x = bx0 + total + rect.width() * 0.050;
                txt(p, Pos2::new(gear_x, cy), &gear_s, rect.height() * 0.40, gear_c, st.outline);
                if let Some(fill) = shift {
                    // thin shift bar above the gear: fills left->right with RPM, solid red at max
                    let bw = rect.width() * 0.06;
                    let bh = (rect.height() * 0.035).max(2.0);
                    let bx = gear_x - bw / 2.0;
                    let by = cy - rect.height() * 0.285;
                    p.rect_filled(Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bh)), Rounding::ZERO, track_c);
                    p.rect_filled(Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw * fill, bh)), Rounding::ZERO, RED);
                }
                let sx = gear_x + rect.width() * 0.068;
                // speed/km-h block centered on the gear height (top speed, bottom km/h)
                txt(p, Pos2::new(sx, cy - rect.height() * 0.06), &format!("{}", cur.speed_kph.round() as i32), rect.height() * 0.21, top_c, st.outline);
                txt(p, Pos2::new(sx, cy + rect.height() * 0.12), "km/h", rect.height() * 0.09, Color32::from_rgb(150, 150, 155), st.outline);

                // steering wheel image, rotated by steering (2 triangles, cheap)
                let wc = Pos2::new(rect.max.x - rect.height() / 2.0, cy);
                // same 6px margin as the trace canvas top/bottom/right; never touches the canvas
                let wr = rect.height() / 2.0 - 6.0;
                let tex = &self.wheel;
                let rot = cur.steering * 2.2;
                let (sin, cos) = rot.sin_cos();
                let corners = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                let uvs = [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
                let vertices = corners
                    .iter()
                    .zip(uvs)
                    .map(|(&(x, y), (u, v))| egui::epaint::Vertex {
                        pos: wc + Vec2::new(x * cos - y * sin, x * sin + y * cos) * wr,
                        uv: Pos2::new(u, v),
                        color: Color32::WHITE,
                    })
                    .collect();
                p.add(egui::epaint::Shape::mesh(egui::epaint::Mesh {
                    indices: vec![0, 1, 2, 0, 2, 3],
                    vertices,
                    texture_id: tex.id(),
                }));
            });
        // Settings viewport always registered (hidden when closed) so its window
        // exists up front: tray_proc can ShowWindow it directly even when no frame runs.
        {
            let st_arc = self.settings.clone();
            let settings_visible = self.show_settings;
            ctx.show_viewport_deferred(
                settings_vid(),
                egui::ViewportBuilder::default()
                    .with_inner_size([420.0, 440.0])
                    .with_resizable(false)
                    .with_always_on_top() // above borderless LMU, like the overlay pill
                    .with_visible(self.show_settings)
                    .with_title("LMU-OSD Settings"),
                move |sctx, _class| {
                    if !settings_visible {
                        // invisible deferred viewport otherwise defaults to immediate repaint,
                        // which spins the root loop at vsync (CPU/GPU churn measured 2026-12-14)
                        sctx.request_repaint_after(Duration::from_millis(500));
                        return; // hidden window: no widget layout/draw work at all
                    }
                    // visible + idle: no heartbeat; egui repaints on input/animations and root wakes
                    // this viewport on external setting reloads (kills idle Settings CPU/GPU churn).
                    egui::CentralPanel::default().show(sctx, |ui| {
                        // settings-only typography/spacing: clone-on-write on this Ui, pill unaffected
                        ui.style_mut().text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(15.5));
                        ui.style_mut().text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(15.5));
                        ui.style_mut().text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 2.0);
                        ui.spacing_mut().button_padding = egui::vec2(10.0, 4.0);
                        ui.spacing_mut().slider_width = 280.0;
                        let mut st = st_arc.lock().unwrap();
                        ui.heading("LMU-OSD Settings");
                        ui.separator();
                        ui.label(egui::RichText::new("Display").strong().size(16.5));
                        ui.horizontal(|ui| {
                            ui.label("Size");
                            for (i, label) in ["Small", "Normal", "Large"].iter().enumerate() {
                                if ui.selectable_label(st.scale_idx == i, *label).clicked() {
                                    st.scale_idx = i;
                                }
                            }
                        });
                        ui.label("Opacity");
                        ui.add(egui::Slider::new(&mut st.opacity_pct, 30..=100).suffix("%"));
                        ui.label("Background dim");
                        ui.add(egui::Slider::new(&mut st.bg_dim_pct, 0..=90).suffix("%"));
                        ui.checkbox(&mut st.outline, "Text outline (over background)");
                        ui.checkbox(&mut st.show_pct, "Show pedal %");
                        ui.checkbox(&mut st.borders, "Panel borders");
                        ui.separator();
                        ui.label(egui::RichText::new("Behavior").strong().size(16.5));
                        ui.checkbox(&mut st.locked, "Locked (click-through)");
                        ui.checkbox(&mut st.autohide, "Auto-hide when off-track");
                        ui.separator();
                        ui.label(egui::RichText::new("Images").strong().size(16.5));
                        ui.label(egui::RichText::new("Drop bg.bmp (BMP, ~4.3:1, top-center) and\nwheel.bmp (32-bit, square, centered, transparent)\nbeside the exe. Live in ~1s; delete = default.").size(12.5));
                        ui.separator();
                        ui.label(egui::RichText::new("App").strong().size(16.5));
                        if ui.button("Quit overlay").clicked() {
                            st.quit_requested = true;
                        }
                        if sctx.input(|i| i.viewport().close_requested()) {
                            st.close_requested = true;
                        }
                    });
                },
            );
            if self.focus_settings > 0 {
                let h = settings_hwnd();
                let done = !h.is_null() && unsafe { GetForegroundWindow() == h };
                if done {
                    self.focus_settings = 0;
                } else {
                    if !h.is_null() {
                        self.focus_settings -= 1; // only burn retries once the window exists
                    }
                    ctx.send_viewport_cmd_to(settings_vid(), ViewportCommand::Focus);
                    // egui's Focus does not win against the foreground lock (or a fullscreen game),
                    // so also force it at the Win32 level until it sticks
                    if !h.is_null() {
                        unsafe { force_foreground(h) };
                    }
                    ctx.request_repaint(); // retry on the next frame
                }
            }
            // deferred pass runs after this read, so diff against last frame's applied state, not same-frame snapshot
            let cur = *self.settings.lock().unwrap();
            let changed = cur.locked != self.applied_settings.locked
                || cur.scale_idx != self.applied_settings.scale_idx
                || cur.autohide != self.applied_settings.autohide
                || cur.opacity_pct != self.applied_settings.opacity_pct
                || cur.bg_dim_pct != self.applied_settings.bg_dim_pct
                || cur.outline != self.applied_settings.outline
                || cur.show_pct != self.applied_settings.show_pct
                || cur.borders != self.applied_settings.borders;
            if changed {
                self.visible_until = std::time::Instant::now() + Duration::from_secs(3);
                if cur.locked != self.applied_settings.locked {
                    ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(cur.locked));
                }
                if cur.scale_idx != self.applied_settings.scale_idx {
                    let f = SCALES[cur.scale_idx];
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(BASE_SIZE[0] * f, BASE_SIZE[1] * f)));
                }
                self.save_cfg();
            }
            self.applied_settings = cur;
            if cur.close_requested {
                self.show_settings = false;
                self.settings.lock().unwrap().close_requested = false;
                self.visible_until = std::time::Instant::now() + Duration::from_secs(3);
                ctx.request_repaint(); // apply hidden builder immediately
            }
            if cur.quit_requested {
                self.quit();
            }
        }
    }
}

/// Kill other overlay instances: stacked duplicates hide opacity/settings changes (old pill on top).
fn kill_other_instances() {
    use std::os::windows::process::CommandExt;
    let my_pid = std::process::id().to_string();
    let Ok(out) = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq lmu-osd.exe", "/FO", "CSV", "/NH"])
        .creation_flags(0x0800_0000)
        .output()
    else {
        return;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let fields: Vec<&str> = line.split('"').collect();
        if let Some(pid) = fields.get(3) {
            if *pid != my_pid && pid.chars().all(|c| c.is_ascii_digit()) && !pid.is_empty() {
                let _ = std::process::Command::new("taskkill")
                    .args(["/PID", pid, "/F"])
                    .creation_flags(0x0800_0000)
                    .status();
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    kill_other_instances();
    let shared = Arc::new(Mutex::new(Shared::default()));

    let cfg = load_config();
    let (ttx, trx) = std::sync::mpsc::channel();
    let _ = TRAY_TX.set(ttx);
    let tray_hwnd = create_tray_window();
    let f = SCALES[cfg.scale_idx];
    let mut vb = ViewportBuilder::default()
        .with_inner_size([BASE_SIZE[0] * f, BASE_SIZE[1] * f])
        .with_transparent(true)
        .with_decorations(false)
        .with_always_on_top()
        .with_mouse_passthrough(cfg.locked)
        .with_resizable(false)
        .with_icon(egui::IconData { rgba: LOGO_RGBA.to_vec(), width: LOGO_PX as u32, height: LOGO_PX as u32 })
        .with_title("LMU-OSD");
    if let Some(pos) = cfg.pos {
        vb = vb.with_position([pos.x, pos.y]);
    }
    let options = eframe::NativeOptions {
        viewport: vb,
        ..Default::default()
    };
    eframe::run_native(
        "LMU-OSD",
        options,
        Box::new(move |cc| {
            // shortcut: feathering off cuts tessellation cost; edges slightly harder.
            cc.egui_ctx.tessellation_options_mut(|o| o.feathering = false);
            let img = load_wheel_bmp(&wheel_path()).unwrap_or_else(embedded_wheel);
            let wheel = cc.egui_ctx.load_texture("wheel", img, egui::TextureOptions::LINEAR);
            let bg_tex = load_bg_bmp(&bg_path()).map(|img| cc.egui_ctx.load_texture("bg", img, egui::TextureOptions::LINEAR));
            let s2 = shared.clone();
            let rctx = cc.egui_ctx.clone();
            std::thread::spawn(move || reader(s2, rctx));
            Ok(Box::new(App::new(shared, wheel, bg_tex, UiSettings {
                locked: cfg.locked,
                scale_idx: cfg.scale_idx,
                autohide: cfg.autohide,
                opacity_pct: cfg.opacity,
                bg_dim_pct: cfg.bg_dim,
                outline: cfg.outline,
                show_pct: cfg.show_pct,
                borders: cfg.borders,
                close_requested: false,
                quit_requested: false,
            }, trx, tray_hwnd)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        bar_caps, bar_layout, bar_parts, border_rects, cover_crop, effective_max_rpm, gear_color, logo_icon, parse_bmp_square, sane_max_rpm, shift_fill,
        telemetry_changed, trace_steps, trace_x, update_learned_peak, Sample, DIM_C, RED,
    };
    use eframe::egui::{pos2, Color32, Rect};

    #[test]
    fn trace_x_fills_plot_edges() {
        let plot = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 10.0));
        // oldest visible sample -> left edge, newest -> right edge
        assert_eq!(trace_x(10.0, 5.0, 5.0, plot), plot.min.x);
        assert_eq!(trace_x(10.0, 10.0, 5.0, plot), plot.max.x);
    }

    #[test]
    fn visible_range_starts_at_left_edge() {
        // 300 samples @ 60 Hz span ~4.98 s: old fixed 5 s divisor left a gap on the left
        let history: Vec<Sample> = (0..300)
            .map(|i| Sample { t: i as f32 / 60.0, ..Default::default() })
            .collect();
        let t_latest = history.last().unwrap().t;
        let window = 5.0f32;
        let first = history
            .partition_point(|s| t_latest - s.t > window)
            .min(history.len() - 2);
        let span = (t_latest - history[first].t).clamp(0.5, window);
        let plot = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 10.0));
        assert_eq!(trace_x(t_latest, history[first].t, span, plot), plot.min.x);
        assert_eq!(trace_x(t_latest, t_latest, span, plot), plot.max.x);
    }

    #[test]
    fn bmp_wheel_center_crops_without_stretch() {
        // synthetic 4x2 32bpp bottom-up BMP; center crop keeps columns B,C / F,G
        let px = |r: u8, g: u8, b: u8, a: u8| [b, g, r, a]; // BMP byte order BGRA
        let (a, b, c, d) = (px(1, 1, 1, 255), px(10, 20, 30, 255), px(40, 50, 60, 128), px(2, 2, 2, 255));
        let (e, f, g, h) = (px(3, 3, 3, 255), px(70, 80, 90, 255), px(100, 110, 120, 255), px(4, 4, 4, 255));
        let mut bmp = vec![0u8; 54];
        bmp[0..2].copy_from_slice(b"BM");
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&4i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&2i32.to_le_bytes()); // +h = bottom-up
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&32u16.to_le_bytes());
        for row in [e, f, g, h, a, b, c, d] {
            bmp.extend_from_slice(&row);
        }
        let (size, out) = parse_bmp_square(&bmp).unwrap();
        assert_eq!(size, [2, 2]);
        assert_eq!(out, vec![10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 255, 100, 110, 120, 255]);
        // garbage / oversized widths are rejected, never partially parsed
        assert!(parse_bmp_square(b"not a bmp").is_none());
        // BI_BITFIELDS V5 variant (real editors): 124-byte header, standard BGRA masks
        let mut bf = vec![0u8; 138];
        bf[..54].copy_from_slice(&bmp[..54]);
        bf[10..14].copy_from_slice(&138u32.to_le_bytes());
        bf[14..18].copy_from_slice(&124u32.to_le_bytes());
        bf[30..34].copy_from_slice(&3u32.to_le_bytes());
        for (i, m) in [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000].iter().enumerate() {
            bf[54 + i * 4..58 + i * 4].copy_from_slice(&m.to_le_bytes());
        }
        bf.extend_from_slice(&bmp[54..]);
        assert_eq!(parse_bmp_square(&bf).unwrap().1, vec![10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 255, 100, 110, 120, 255]);
        bf[54..58].copy_from_slice(&0u32.to_le_bytes()); // non-standard mask -> reject
        assert!(parse_bmp_square(&bf).is_none());
        bmp[18..22].copy_from_slice(&2000i32.to_le_bytes());
        assert!(parse_bmp_square(&bmp).is_none());
    }

    #[test]
    fn cover_crop_top_anchored_no_stretch() {
        // patterned RGBA: R encodes x, G encodes y
        let mk = |w: usize, h: usize| -> Vec<u8> {
            let mut v = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    v.extend_from_slice(&[x as u8, y as u8, 0, 255]);
                }
            }
            v
        };
        // wide 10x2 (aspect 5.0 > 4.3): center crop to 9x2 (rows kept, x0=0? (10-9)/2=0)
        let (size, out) = cover_crop(10, 2, &mk(10, 2));
        assert_eq!(size, [9, 2]);
        assert_eq!(out[0], 0); // first kept column x=0 (x0=(10-9)/2=0)
        assert_eq!(out[1], 0);
        // tall 2x10: top-anchored crop to 2x1 (vh = round(20/43)=0 -> clamp 1), keeps top row
        let (size, out) = cover_crop(2, 10, &mk(2, 10));
        assert_eq!(size, [2, 1]);
        assert_eq!(out, vec![0, 0, 0, 255, 1, 0, 0, 255]); // top row only (y=0)
    }

    #[test]
    fn embedded_logo_decodes_to_tray_icon() {
        assert!(!logo_icon().is_null());
    }

    #[test]
    fn bar_layout_full_canvas_when_pct_hidden() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(430.0, 100.0));
        let trace = Rect::from_min_max(pos2(6.0, 6.0), pos2(6.0 + 430.0 * 0.495, 94.0));
        // numbers hidden: bars match trace canvas top/bottom
        let (top, h) = bar_layout(rect, trace, false);
        assert_eq!(top, trace.min.y);
        assert!((top + h - trace.max.y).abs() < 1e-4);
        assert!((h - trace.height()).abs() < 1e-4);
        // numbers shown: old layout restored (number row above the bar)
        let (top, h) = bar_layout(rect, trace, true);
        assert_eq!(top, rect.min.y + rect.height() * 0.18);
        assert!((top + h - trace.max.y).abs() < 1e-4);
    }

    #[test]
    fn bar_parts_three_segments_with_1px_gaps() {
        // 100% DPI: 4px cap, 1px gap, body, 1px gap, 4px cap; total = bar_h
        let parts = bar_parts(10.0, 73.0, 1.0);
        assert_eq!(parts[0], (10.0, 4.0));
        assert_eq!(parts[1], (15.0, 63.0));
        assert_eq!(parts[2], (79.0, 4.0));
        // gaps between segments are exactly 1px
        assert!((parts[1].0 - (parts[0].0 + parts[0].1) - 1.0).abs() < 1e-4);
        assert!((parts[2].0 - (parts[1].0 + parts[1].1) - 1.0).abs() < 1e-4);
        assert!((parts[2].0 + parts[2].1 - 83.0).abs() < 1e-4);
    }

    #[test]
    fn bar_parts_snap_to_physical_pixels_at_any_dpi() {
        // 100/125/150/200%: snapped edges, cap = round(4*ppp), gap exactly 1 physical px top + bottom
        for ppp in [1.0_f32, 1.25, 1.5, 2.0] {
            let parts = bar_parts(6.0, 88.0, ppp);
            let top_px = (parts[0].0 * ppp).round();
            let top_cap_px = (parts[0].1 * ppp).round();
            let body_px = (parts[1].0 * ppp).round();
            let body_h_px = (parts[1].1 * ppp).round();
            let bot_px = (parts[2].0 * ppp).round();
            let bot_cap_px = (parts[2].1 * ppp).round();
            // every edge is an integer physical pixel
            for v in [parts[0].0, parts[0].1, parts[1].0, parts[1].1, parts[2].0, parts[2].1] {
                assert!((v * ppp - (v * ppp).round()).abs() < 1e-4, "edge {v} not pixel-snapped at {ppp}");
            }
            // top gap == bottom gap == exactly 1 physical pixel
            assert_eq!(body_px - (top_px + top_cap_px), 1.0, "top gap at {ppp}");
            assert_eq!(bot_px - (body_px + body_h_px), 1.0, "bottom gap at {ppp}");
            assert_eq!(top_cap_px, (4.0 * ppp).round(), "cap at {ppp}");
            assert_eq!(bot_cap_px, top_cap_px, "bottom cap at {ppp}");
        }
    }

    #[test]
    fn border_strips_are_one_physical_pixel_snapped() {
        // fractional fill edges at 125%: 7.5..217.5 physical
        let r = Rect::from_min_max(pos2(6.0, 6.0), pos2(174.0, 94.0));
        let ppp = 1.25;
        let strips = border_rects(r, ppp);
        for s in strips {
            let th = s.width().min(s.height());
            assert!((th * ppp - 1.0).abs() < 1e-4, "strip thickness not 1 physical px");
            for v in [s.min.x, s.min.y, s.max.x, s.max.y] {
                assert!((v * ppp - (v * ppp).round()).abs() < 1e-4, "edge {v} not pixel-snapped");
            }
        }
        // outward snap covers fractional fill edges (no sliver of fill outside the border)
        assert!(strips[0].min.y <= r.min.y + 1e-4);
        assert!(strips[1].max.y >= r.max.y - 1e-4);
        assert!(strips[2].min.x <= r.min.x + 1e-4);
        assert!(strips[3].max.x >= r.max.x - 1e-4);
    }

    #[test]
    fn bar_caps_match_reference_states() {
        // none / 1% / 50% / 100%
        assert_eq!(bar_caps(0.0), (false, false));
        assert_eq!(bar_caps(0.004), (false, false));
        assert_eq!(bar_caps(0.005), (false, true));
        assert_eq!(bar_caps(0.01), (false, true));
        assert_eq!(bar_caps(0.5), (false, true));
        assert_eq!(bar_caps(0.994), (false, true));
        assert_eq!(bar_caps(0.995), (true, true));
        assert_eq!(bar_caps(1.0), (true, true));
    }

    #[test]
    fn shift_indicator_threshold_and_sanity() {
        // car max RPM sanity check: finite, 1,000-30,000
        assert_eq!(sane_max_rpm(8000.0), 8000.0);
        assert_eq!(sane_max_rpm(1_000.0), 1_000.0);
        assert_eq!(sane_max_rpm(30_000.0), 30_000.0);
        assert_eq!(sane_max_rpm(999.0), 0.0);
        assert_eq!(sane_max_rpm(30_001.0), 0.0);
        assert_eq!(sane_max_rpm(f64::NAN), 0.0);
        assert_eq!(sane_max_rpm(f64::INFINITY), 0.0);
        assert_eq!(sane_max_rpm(0.0), 0.0);
        // telemetry max wins; learned peak fallback; 0 = unknown
        assert_eq!(effective_max_rpm(8000.0, 7000.0), 8000.0);
        assert_eq!(effective_max_rpm(0.0, 7000.0), 7000.0);
        assert_eq!(effective_max_rpm(0.0, 0.0), 0.0);
        // warning at >=95% max, forward gears only; fill = rpm/max
        assert_eq!(shift_fill(true, 3, 7599.0, 8000.0), None);
        let fill = shift_fill(true, 3, 7600.0, 8000.0).unwrap();
        assert!((fill - 0.95).abs() < 1e-6);
        assert_eq!(shift_fill(true, 3, 8000.0, 8000.0), Some(1.0));
        assert_eq!(shift_fill(true, 3, 8500.0, 8000.0), Some(1.0));
        assert_eq!(shift_fill(true, 0, 8000.0, 8000.0), None);
        assert_eq!(shift_fill(true, -1, 8000.0, 8000.0), None);
        assert_eq!(shift_fill(false, 3, 8000.0, 8000.0), None);
        assert_eq!(shift_fill(true, 3, 7600.0, 0.0), None); // no max yet -> no warning
    }

    #[test]
    fn learned_peak_records_rpm_before_forward_upshift() {
        let mk = |gear: i32, rpm: f32| Sample { gear, rpm, ..Default::default() };
        // 1->2 records prev rpm
        assert_eq!(update_learned_peak(0.0, Some(&mk(1, 6800.0)), &mk(2, 4200.0)), 6800.0);
        // higher upshift rpm updates peak
        assert_eq!(update_learned_peak(6800.0, Some(&mk(2, 7100.0)), &mk(3, 4500.0)), 7100.0);
        // lower upshift rpm keeps peak
        assert_eq!(update_learned_peak(7100.0, Some(&mk(3, 6500.0)), &mk(4, 4200.0)), 7100.0);
        // downshift / N->1 / R->N / no prev / zero rpm ignored
        assert_eq!(update_learned_peak(7100.0, Some(&mk(4, 7200.0)), &mk(3, 5000.0)), 7100.0);
        assert_eq!(update_learned_peak(0.0, Some(&mk(0, 5000.0)), &mk(1, 3000.0)), 0.0);
        assert_eq!(update_learned_peak(0.0, Some(&mk(-1, 5000.0)), &mk(0, 2000.0)), 0.0);
        assert_eq!(update_learned_peak(0.0, None, &mk(1, 3000.0)), 0.0);
        assert_eq!(update_learned_peak(0.0, Some(&mk(1, 0.0)), &mk(2, 4000.0)), 0.0);
        // learned fallback: first upshift at 7000 -> warning threshold 6650, no warning before
        let max = effective_max_rpm(0.0, 7000.0);
        assert_eq!(shift_fill(true, 3, 6649.0, max), None);
        assert!(shift_fill(true, 3, 6650.0, max).is_some());
    }

    #[test]
    fn adaptive_fps_detects_visible_telemetry_changes() {
        let base = Sample { throttle: 0.5, brake: 0.2, steering: -0.1, abs_active: false, gear: 3, speed_kph: 120.0, rpm: 6000.0, max_rpm: 8000.0, ..Default::default() };
        assert!(!telemetry_changed(&base, &base));
        // sub-epsilon noise stays steady (15fps)
        let mut b = base;
        b.throttle += 0.001;
        b.speed_kph += 0.04;
        b.rpm += 20.0;
        assert!(!telemetry_changed(&base, &b));
        // each visible field change requests 30fps
        for f in [
            (|s: &mut Sample| s.throttle += 0.01) as fn(&mut Sample),
            |s| s.brake += 0.01,
            |s| s.steering += 0.01,
            |s| s.gear += 1,
            |s| s.speed_kph += 0.1,
            |s| s.abs_active = true,
            |s| s.rpm += 30.0,
            |s| s.max_rpm += 1.0,
        ] {
            let mut c = base;
            f(&mut c);
            assert!(telemetry_changed(&base, &c));
        }
    }

    #[test]
    fn trace_subdivision_follows_horizontal_spacing() {
        assert_eq!(trace_steps(0.5), 0); // steady 60Hz sample spacing at 213px/5s
        assert_eq!(trace_steps(1.0), 0);
        assert_eq!(trace_steps(1.5), 2);
        assert_eq!(trace_steps(2.0), 2);
        assert_eq!(trace_steps(2.5), 4);
    }

    #[test]
    fn gear_colors_follow_shift_warning() {
        // forward gears white normally, red in warning zone
        assert_eq!(gear_color(true, 3, false), Color32::WHITE);
        assert_eq!(gear_color(true, 3, true), RED);
        assert_eq!(gear_color(true, 5, false), Color32::WHITE);
        // R stays red, N stays white; warning irrelevant for R/N
        assert_eq!(gear_color(true, -1, false), RED);
        assert_eq!(gear_color(true, 0, false), Color32::WHITE);
        assert_eq!(gear_color(true, 0, true), Color32::WHITE);
        // disconnected stays dim
        assert_eq!(gear_color(false, 3, false), DIM_C);
        assert_eq!(gear_color(false, -1, true), DIM_C);
    }
}
