#![windows_subsystem = "windows"]

// LMU telemetry overlay. Mapping layout (LMU 1.4.2 x64 SDK, cross-checked vs
// kerb + lmu-shared-memory): LMU_Data = 324_820 B, telemetry @128_464, vehicle 1_888 B.
use std::{
    collections::VecDeque,
    mem::offset_of,
    sync::{
        atomic::{AtomicI32, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2, ViewportBuilder,
    ViewportCommand,
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND},
        Graphics::Gdi::{CombineRgn, CreateEllipticRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR},
        System::{
            Memory::{
                MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, MEMORY_MAPPED_VIEW_ADDRESS,
                FILE_MAP_READ, FILE_MAP_WRITE,
            },
            Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE},
        },
        UI::WindowsAndMessaging::{
            GetWindowLongPtrW, IsWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
            GWL_EXSTYLE, LWA_ALPHA, WS_EX_LAYERED,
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
const WHEEL_PX: usize = 256;
const WHEEL_RGBA: &[u8] = include_bytes!("../assets/wheel.rgba"); // grey bg keyed transparent
const _: () = assert!(WHEEL_RGBA.len() == WHEEL_PX * WHEEL_PX * 4);
use lmu_telemetry_overlay::{load_config, save_config, Config, BASE_SIZE, SCALES};

/// Player vehicle, exact offsets only — wheels/other fields opaque (YAGNI).
/// abs_active @746 = ABS actively modulating now; ABS assist setting is @756.
#[repr(C, packed(4))]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct Vehicle {
    id: i32,                    // 0
    delta_time: f64,            // 4
    elapsed: f64,               // 12
    _unused1: [u8; 164],        // 20..184 (lap, names, pos)
    local_vel: [f64; 3],        // 184
    _unused2: [u8; 144],        // 208..352 (accel, ori, rot)
    gear: i32,                  // 352: -1 R, 0 N, 1.. forward
    _unused3: [u8; 32],         // 356..388 (rpm, temps, clutch_rpm)
    unfiltered_throttle: f64,   // 388
    unfiltered_brake: f64,      // 396
    unfiltered_steering: f64,   // 404
    unfiltered_clutch: f64,     // 412
    filtered_throttle: f64,     // 420
    filtered_brake: f64,        // 428
    filtered_steering: f64,     // 436
    filtered_clutch: f64,       // 444
    steering_shaft_torque: f64, // 452 Nm, signed
    _unused4: [u8; 286],        // 460..746
    abs_active: u8,             // 746
    _suffix: [u8; 1_141],       // ..1888
}

const _: () = assert!(offset_of!(Vehicle, local_vel) == 184);
const _: () = assert!(offset_of!(Vehicle, gear) == 352);
const _: () = assert!(offset_of!(Vehicle, unfiltered_throttle) == 388);
const _: () = assert!(offset_of!(Vehicle, filtered_steering) == 436);
const _: () = assert!(offset_of!(Vehicle, steering_shaft_torque) == 452);
const _: () = assert!(offset_of!(Vehicle, abs_active) == 746);
const _: () = assert!(std::mem::size_of::<Vehicle>() == VEHICLE_SIZE);

#[derive(Clone, Copy, Default)]
struct Sample {
    throttle: f32,
    brake: f32,
    ffb: f32, // 0..1 smoothed |torque|
    steering: f32,
    abs_active: bool,
    gear: i32,
    speed_kph: f32,
    elapsed_bits: u64,
    t: f32, // game elapsed seconds, trace x-axis
}

#[derive(Default)]
struct Shared {
    history: VecDeque<Sample>,
    latest: Option<Sample>,
    connected: bool,
    mapping_open: bool,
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
    /// shortcut: if lock mapping missing, read unlocked — rare torn sample, upgrade: retry-open lock.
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
    let mut ffb_smooth: f32;
    loop {
        let Some(mut map) = Mapping::open() else {
            {
                let mut g = shared.lock().unwrap();
                g.connected = false;
                g.mapping_open = false;
            }
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        shared.lock().unwrap().mapping_open = true;
        ffb_smooth = 0.0;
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
                    // shortcut: FFB bar = |torque| / 12 Nm, EMA-smoothed; scale saturates on strong FFB.
                    // upgrade: adaptive peak normalization once live range known.
                    let tq = v.steering_shaft_torque;
                    let mag = if tq.is_finite() { (tq.abs() / 12.0).clamp(0.0, 1.0) as f32 } else { 0.0 };
                    ffb_smooth += (mag - ffb_smooth) * 0.35;
                    let s = Sample {
                        throttle: pedal(v.unfiltered_throttle),
                        brake: pedal(v.unfiltered_brake),
                        ffb: ffb_smooth,
                        // shortcut: normalized filtered steering -1..1 drives ring; no arm-angle field in LMU struct.
                        steering: steer(v.filtered_steering),
                        abs_active: v.abs_active != 0,
                        gear: v.gear,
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
                        }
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
            if ticks % 60 == 0 && !map.source_alive() {
                break;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        {
            let mut g = shared.lock().unwrap();
            g.connected = false;
            g.mapping_open = false;
            g.latest = None;
            g.history.clear();
        }
        last_elapsed = None;
    }
}

// ---------- overlay UI ----------

const GREEN: Color32 = Color32::from_rgb(46, 204, 113);
const RED: Color32 = Color32::from_rgb(231, 76, 60);
const YELLOW: Color32 = Color32::from_rgb(241, 196, 15);
const FFB_C: Color32 = Color32::from_rgb(79, 163, 224);
const TRACK_C: Color32 = Color32::from_rgb(44, 44, 48);

struct App {
    shared: Arc<Mutex<Shared>>,
    locked: bool, // click-through on
    last_bits: Option<u64>,
    last_connected: bool,
    wheel: Option<egui::TextureHandle>,
    scale_idx: usize,
    last_outer: Option<Rect>,
    saved_pos: Option<Pos2>,
    last_save: std::time::Instant,
    hwnd: HWND,
    is_hidden: bool,
    autohide: bool,
    opacity: f32,
    cfg_mtime: Option<std::time::SystemTime>,
    cfg_check: std::time::Instant,
    region_size: (i32, i32),
    applied_opacity: f32,
    was_connected: bool,
    visible_until: std::time::Instant,
    connected_since: Option<std::time::Instant>,
    last_data_at: std::time::Instant,
}

impl App {
    fn new(shared: Arc<Mutex<Shared>>, wheel: Option<egui::TextureHandle>, locked: bool, scale_idx: usize, autohide: bool, opacity: f32) -> Self {
        Self {
            shared,
            locked,
            last_bits: None,
            last_connected: false,
            wheel,
            scale_idx,
            last_outer: None,
            saved_pos: None,
            last_save: std::time::Instant::now(),
            hwnd: std::ptr::null_mut(),
            is_hidden: false,
            autohide,
            opacity,
            cfg_mtime: std::fs::metadata(lmu_telemetry_overlay::config_path()).and_then(|m| m.modified()).ok(),
            cfg_check: std::time::Instant::now(),
            region_size: (0, 0),
            applied_opacity: -1.0,
            was_connected: false,
            visible_until: std::time::Instant::now() + Duration::from_secs(3),
            connected_since: None,
            last_data_at: std::time::Instant::now(),
        }
    }

    fn save_cfg(&mut self) {
        let pos = self.last_outer.map(|r| r.min);
        self.saved_pos = pos;
        save_config(&Config {
            pos,
            locked: self.locked,
            scale_idx: self.scale_idx,
            autohide: self.autohide,
            opacity: (self.opacity * 100.0) as u32,
        });
        self.cfg_mtime = std::fs::metadata(lmu_telemetry_overlay::config_path()).and_then(|m| m.modified()).ok();
    }

}

fn txt(p: &egui::Painter, pos: Pos2, s: &str, size: f32, c: Color32) {
    p.text(pos, Align2::CENTER_CENTER, s, FontId::proportional(size), c);
}


impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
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
                }
            }
        }
        // OS window region (rect + right semicircle): corners clipped by DWM, no alpha-corner bars in capture/game.
        if !self.hwnd.is_null() {
            let ppp = ctx.pixels_per_point();
            if let Some(inner) = ctx.input(|i| i.viewport().inner_rect) {
                let size = ((inner.width() * ppp) as i32, (inner.height() * ppp) as i32);
                if size != self.region_size && size.0 > size.1 && size.1 > 0 {
                    self.region_size = size;
                    let (w, h) = size;
                    unsafe {
                        let left = CreateRectRgn(0, 0, w - h / 2, h);
                        let cap = CreateEllipticRgn(w - h, 0, w, h);
                        let rgn = CreateRectRgn(0, 0, 0, 0);
                        CombineRgn(rgn, left, cap, RGN_OR);
                        DeleteObject(left);
                        DeleteObject(cap);
                        SetWindowRgn(self.hwnd, rgn, 1);
                    }
                }
            }
        }
        let (history, latest, connected, mapping_open) = {
            let g = self.shared.lock().unwrap();
            (g.history.iter().copied().collect::<Vec<_>>(), g.latest, g.connected, g.mapping_open)
        };
        let cur_bits = latest.map(|s| s.elapsed_bits);
        let new_data = cur_bits != self.last_bits || connected != self.last_connected;
        if cur_bits.is_some() && cur_bits != self.last_bits {
            self.last_data_at = std::time::Instant::now();
        }
        self.last_bits = cur_bits;
        self.last_connected = connected;
        // Perf: repaint only on new elapsed sample. Driving capped 30fps (smooth, ~2% GPU), idle heartbeat.
        // shortcut: literal 0% GPU impossible while animating a trace; target near-zero idle, low driving.
        // upgrade: stop repaint entirely when disconnected after first paint.
        ctx.request_repaint_after(Duration::from_millis(if new_data {
            33
        } else if connected {
            200
        } else {
            500
        }));
        // live-reload config written by settings exe (checked 1/s)
        if self.cfg_check.elapsed() > Duration::from_secs(1) {
            self.cfg_check = std::time::Instant::now();
            let mt = std::fs::metadata(lmu_telemetry_overlay::config_path()).and_then(|m| m.modified()).ok();
            if mt != self.cfg_mtime {
                self.cfg_mtime = mt;
                let c = load_config();
                // only real setting changes refresh grace (own position saves must not keep pill alive)
                if c.locked != self.locked
                    || c.scale_idx != self.scale_idx
                    || c.autohide != self.autohide
                    || (c.opacity as f32 / 100.0 - self.opacity).abs() > 0.001
                {
                    self.visible_until = std::time::Instant::now() + Duration::from_secs(3);
                }
                if c.locked != self.locked {
                    self.locked = c.locked;
                    ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(self.locked));
                }
                self.autohide = c.autohide;
                self.opacity = c.opacity as f32 / 100.0;
                if c.scale_idx != self.scale_idx {
                    self.scale_idx = c.scale_idx;
                    let f = SCALES[self.scale_idx];
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(BASE_SIZE[0] * f, BASE_SIZE[1] * f)));
                }
            }
        }
        // Window-level opacity (LWA_ALPHA): DWM blends whole window even over fullscreen flip surfaces,
        // where per-pixel egui alpha gets discarded/premultiplied dark. Elements draw opaque underneath.
        if !self.hwnd.is_null() {
            // winit strips WS_EX_LAYERED every frame; re-assert before paint or LWA silently fails
            unsafe {
                let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                if ex & WS_EX_LAYERED as isize == 0 {
                    SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
                    SetWindowPos(self.hwnd, std::ptr::null_mut(), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0004 | 0x0020);
                    self.applied_opacity = -1.0;
                }
            }
            if (self.opacity - self.applied_opacity).abs() > 0.001 {
                self.applied_opacity = self.opacity;
                unsafe { SetLayeredWindowAttributes(self.hwnd, 0, (self.opacity * 255.0) as u8, LWA_ALPHA); }
            }
        }
        if !self.is_hidden {
            if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                self.last_outer = Some(outer);
            }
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
        if connected && !self.was_connected {
            self.connected_since = Some(now);
        }
        if !connected && self.was_connected {
            // only real sessions refresh grace; brief menu flaps must not keep pill alive forever
            if self.connected_since.is_some_and(|t| now.duration_since(t) >= Duration::from_secs(2)) {
                self.visible_until = now + Duration::from_secs(3);
            }
            self.connected_since = None;
        }
        self.was_connected = connected;
        // auto-hide by drawing nothing: window never moves, so it always reappears next frame on track.
        // (Off-screen parking was tried §18-32: restore unreliable under game occlusion — reverted.)
        let stale = now.duration_since(self.last_data_at) > Duration::from_secs(3);
        let desired_hidden = self.autohide && now > self.visible_until && (!connected || stale);
        self.is_hidden = desired_hidden;
        if desired_hidden {
            return;
        }
        let cur = latest.unwrap_or_default();

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let rect = ui.available_rect_before_wrap();
                let p = ui.painter();

                // outer pill: square left, semicircular right cap (wheel end)
                let pill_r = Rounding { nw: 0.0, ne: rect.height() / 2.0, sw: 0.0, se: rect.height() / 2.0 };
                p.rect_filled(rect, pill_r, Color32::from_rgba_unmultiplied(18, 18, 20, 242));
                // no pill stroke: 1px arc stroke tessellates into dotted white dashes (feathering off)

                // minimal: no handle/label. Drag anywhere on pill when unlocked.
                if !self.locked {
                    let (pressed, pos) = ui.input(|i| (i.pointer.button_pressed(egui::PointerButton::Primary), i.pointer.latest_pos()));
                    if pressed && pos.is_some_and(|pos| rect.contains(pos)) {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }

                // layout: trace | F/B/T vertical bars | gear+speed | wheel icon
                let cy = rect.center().y;
                let trace = Rect::from_min_max(
                    Pos2::new(rect.min.x + 6.0, rect.min.y + 6.0),
                    Pos2::new(rect.min.x + 6.0 + rect.width() * 0.465, rect.max.y - 6.0),
                );
                p.rect_filled(trace, Rounding::ZERO, Color32::from_rgba_unmultiplied(20, 20, 22, 220));
                for f in [0.25f32, 0.5, 0.75] {
                    let y = trace.bottom() - f * trace.height();
                    p.line_segment(
                        [Pos2::new(trace.min.x + 4.0, y), Pos2::new(trace.max.x - 4.0, y)],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
                    );
                }
                if history.len() >= 2 {
                    // time-based x from game elapsed: poll/frame jitter no longer warps trace speed
                    let t_latest = history.last().unwrap().t;
                    let window = 5.0f32;
                    let pt = |i: usize, v: f32| {
                        let ago = (t_latest - history[i].t).max(0.0);
                        Pos2::new(trace.max.x - ago / window * trace.width(), trace.bottom() - v * trace.height())
                    };
                    // 3-point smoothing, draw-only: dampens single-sample flicker, bars/data untouched
                    let last_smooth = history.len() - 1;
                    let tv = |i: usize| {
                        if i == 0 || i == last_smooth { history[i].throttle } else { (history[i - 1].throttle + 2.0 * history[i].throttle + history[i + 1].throttle) / 4.0 }
                    };
                    let bv = |i: usize| {
                        if i == 0 || i == last_smooth { history[i].brake } else { (history[i - 1].brake + 2.0 * history[i].brake + history[i + 1].brake) / 4.0 }
                    };
                    // segment per sample (perf still trivial: ≤300 lines/frame)
                    let seg = |a: usize, b: usize| {
                        if history[b].t - history[a].t > 0.5 || t_latest - history[b].t > window {
                            return; // pause gap / off-window: break line instead of streaking
                        }
                        p.line_segment([pt(a, tv(a)), pt(b, tv(b))], Stroke::new(2.5_f32, GREEN));
                        let bc = if history[b].abs_active { YELLOW } else { RED };
                        p.line_segment([pt(a, bv(a)), pt(b, bv(b))], Stroke::new(2.5_f32, bc));
                    };
                    // every point: stepped drawing skipped single-sample ABS pulses (flicker)
                    for i in 1..history.len() {
                        seg(i - 1, i);
                    }
                } else if !connected {
                    let msg = if mapping_open { "LMU FOUND · DRIVE TO START" } else { "WAITING FOR LMU" };
                    txt(p, trace.center(), msg, rect.height() * 0.11, Color32::from_rgb(150, 150, 155));
                }
                // vertical bars, leftmost first: FFB, brake, throttle
                let bar_w = rect.height() * 0.12;
                let gap = rect.height() * 0.09;
                let total = 3.0 * bar_w + 2.0 * gap;
                let bx0 = trace.max.x + 6.0;
                let bar_top = rect.min.y + rect.height() * 0.20;
                let bar_h = rect.height() * 0.60;
                let bars = [
                    (cur.ffb, FFB_C, "F"),
                    (cur.brake, if cur.abs_active { YELLOW } else { RED }, "B"),
                    (cur.throttle, GREEN, "T"),
                ];
                let dim_c = Color32::from_rgb(120, 120, 125);
                for (i, (v, color, label)) in bars.iter().enumerate() {
                    let x = bx0 + i as f32 * (bar_w + gap);
                    txt(p, Pos2::new(x + bar_w / 2.0, bar_top - rect.height() * 0.09), &format!("{}", (v * 100.0).round() as i32), rect.height() * 0.09, if connected { Color32::WHITE } else { dim_c });
                    let track = Rect::from_min_size(Pos2::new(x, bar_top), Vec2::new(bar_w, bar_h));
                    p.rect_filled(track, Rounding::ZERO, TRACK_C);
                    let fill_h = v * bar_h;
                    if fill_h > 0.5 {
                        let fill = Rect::from_min_max(
                            Pos2::new(x, bar_top + bar_h - fill_h),
                            Pos2::new(x + bar_w, bar_top + bar_h),
                        );
                        p.rect_filled(fill, Rounding::ZERO, *color);
                    }
                    txt(p, Pos2::new(x + bar_w / 2.0, bar_top + bar_h + rect.height() * 0.09), label, rect.height() * 0.09, Color32::from_rgb(140, 140, 145));
                }

                // gear + speed (horizontal, right of bars)
                let top_c = if connected { Color32::WHITE } else { dim_c };
                let gear_s: String = if !connected {
                    "-".into()
                } else {
                    match cur.gear {
                        -1 => "R".into(),
                        0 => "N".into(),
                        g => g.to_string(),
                    }
                };
                let gear_c = if !connected {
                    dim_c
                } else {
                    match cur.gear {
                        -1 => RED,
                        0 => Color32::WHITE,
                        _ => YELLOW,
                    }
                };
                let gear_x = bx0 + total + rect.width() * 0.056;
                txt(p, Pos2::new(gear_x, cy), &gear_s, rect.height() * 0.40, gear_c);
                let sx = gear_x + rect.width() * 0.068;
                txt(p, Pos2::new(sx, cy - rect.height() * 0.10), &format!("{}", cur.speed_kph.round() as i32), rect.height() * 0.21, top_c);
                txt(p, Pos2::new(sx, cy + rect.height() * 0.12), "km/h", rect.height() * 0.09, Color32::from_rgb(150, 150, 155));

                // steering wheel image, rotated by steering (2 triangles, cheap)
                let wc = Pos2::new(rect.max.x - rect.height() / 2.0, cy);
                let wr = rect.height() * 0.34;
                if let Some(tex) = &self.wheel {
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
                }
            });
    }
}

/// Kill other overlay instances: stacked duplicates hide opacity/settings changes (old pill on top).
fn kill_other_instances() {
    use std::os::windows::process::CommandExt;
    let my_pid = std::process::id().to_string();
    let Ok(out) = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq lmu-telemetry-overlay.exe", "/FO", "CSV", "/NH"])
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
    let f = SCALES[cfg.scale_idx];
    let mut vb = ViewportBuilder::default()
        .with_inner_size([BASE_SIZE[0] * f, BASE_SIZE[1] * f])
        .with_transparent(true)
        .with_decorations(false)
        .with_always_on_top()
        .with_mouse_passthrough(cfg.locked)
        .with_resizable(false)
        .with_title("LMU Telemetry");
    if let Some(pos) = cfg.pos {
        vb = vb.with_position([pos.x, pos.y]);
    }
    let options = eframe::NativeOptions {
        viewport: vb,
        ..Default::default()
    };
    eframe::run_native(
        "LMU Telemetry",
        options,
        Box::new(move |cc| {
            // shortcut: feathering off cuts tessellation cost; edges slightly harder.
            cc.egui_ctx.tessellation_options_mut(|o| o.feathering = false);
            let img = egui::ColorImage::from_rgba_unmultiplied([WHEEL_PX, WHEEL_PX], WHEEL_RGBA);
            let wheel = cc.egui_ctx.load_texture("wheel", img, egui::TextureOptions::LINEAR);
            let s2 = shared.clone();
            let rctx = cc.egui_ctx.clone();
            std::thread::spawn(move || reader(s2, rctx));
            Ok(Box::new(App::new(shared, Some(wheel), cfg.locked, cfg.scale_idx, cfg.autohide, cfg.opacity as f32 / 100.0)))
        }),
    )
}
