#![windows_subsystem = "windows"]

mod bmp;
mod layout;
mod render;
mod settings;
mod telemetry;
mod tray;

use std::{
    sync::{
        atomic::{AtomicIsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime},
};

use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT},
        System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED},
        UI::{
            HiDpi::{
                GetDpiForWindow, SetProcessDpiAwarenessContext,
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            },
            Input::KeyboardAndMouse::ReleaseCapture,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow,
                GetMessageW, GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible,
                PostQuitMessage, RegisterClassW, SendMessageW, SetLayeredWindowAttributes,
                SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW,
                TranslateMessage, GWL_EXSTYLE, GWLP_USERDATA, HTCAPTION, HWND_TOPMOST, LWA_ALPHA,
                MSG, SPI_GETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SWP_NOZORDER, SW_RESTORE, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_DPICHANGED, WM_EXITSIZEMOVE, WM_LBUTTONDOWN, WM_NCLBUTTONDOWN,
                WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
};

use lmu_osd::{config_path, exe_adjacent, load_config, save_config, Config, BASE_SIZE, SCALES};

use crate::{
    bmp::{embedded_wheel, load_bg_bmp, load_wheel_bmp},
    render::Renderer,
    settings::{
        create_settings_window, show_settings_window, sync_controls, WM_SETTINGS_CHANGED,
        WM_SETTINGS_CLOSED, WM_SETTINGS_RESET_POS,
    },
    telemetry::{reader, telemetry_changed, Sample, Shared, HISTORY, WM_APP_DATA},
    tray::{
        create_tray_window, delete_tray_icon, force_foreground, logo_icon, WM_TRAY_OPEN_SETTINGS,
        WM_TRAY_QUIT, WM_TRAY_TOGGLE_SHOW,
    },
};

const TIMER_HOUSEKEEP: usize = 1; // 250ms: topmost/Win+D + 1s config/BMP watch + auto-hide check
const TIMER_REPAINT: usize = 2;   // deferred adaptive repaint when throttled (33ms / 66ms)

static PILL_HWND: AtomicIsize = AtomicIsize::new(0);

fn wheel_path() -> std::path::PathBuf { exe_adjacent("wheel.bmp") }
fn bg_path() -> std::path::PathBuf { exe_adjacent("bg.bmp") }

struct AppState {
    hwnd: HWND,
    tray_hwnd: HWND,
    settings_hwnd: HWND,
    cfg: Arc<Mutex<Config>>,
    applied_cfg: Config,
    shared: Arc<Mutex<Shared>>,
    renderer: Renderer,
    history_buf: Vec<Sample>,
    last_sample: Option<Sample>,
    last_bits: Option<u64>,
    last_connected: bool,
    is_hidden: bool,
    forced_hidden: bool,
    applied_pct: u32,
    visible_until: Instant,
    connected_since: Option<Instant>,
    last_data_at: Instant,
    last_paint_at: Instant,
    repaint_pending: bool,
    cfg_check: Instant,
    cfg_mtime: Option<SystemTime>,
    wheel_mtime: Option<SystemTime>,
    bg_mtime: Option<SystemTime>,
}

impl AppState {
    fn save_current_pos(&mut self) {
        let mut r = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut r) }.is_ok() {
            let mut c = self.cfg.lock().unwrap();
            c.pos = Some([r.left as f32, r.top as f32]);
            save_config(&c);
            self.applied_cfg = *c;
        }
        self.cfg_mtime = std::fs::metadata(config_path()).and_then(|m| m.modified()).ok();
    }

    fn apply_size_and_dpi(&mut self) {
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };
        let ppp = dpi as f32 / 96.0;
        let f = SCALES[self.applied_cfg.scale_idx];
        let pw = (BASE_SIZE[0] * f * ppp).round() as i32;
        let ph = (BASE_SIZE[1] * f * ppp).round() as i32;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND::default(),
                0,
                0,
                pw,
                ph,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.renderer.resize(pw as u32, ph as u32, dpi as f32);
    }

    fn sync_window_styles(&mut self, desired_hidden: bool, cfg: &Config) {
        unsafe {
            let need_layered = desired_hidden || cfg.opacity < 100;
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let mut want = (WS_EX_TOPMOST | WS_EX_NOACTIVATE).0 as isize;
            if need_layered {
                want |= WS_EX_LAYERED.0 as isize;
            }
            if cfg.locked {
                want |= WS_EX_TRANSPARENT.0 as isize;
            }
            if desired_hidden {
                want |= WS_EX_TOOLWINDOW.0 as isize;
            }
            let mask = (WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW).0 as isize;
            if (ex & mask) != want {
                let new_ex = (ex & !mask) | want;
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, new_ex);
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND::default(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                self.applied_pct = u32::MAX;
            }
            if need_layered {
                let eff_pct = if desired_hidden { 0 } else { cfg.opacity };
                if eff_pct != self.applied_pct {
                    self.applied_pct = eff_pct;
                    let alpha = (eff_pct as f32 / 100.0 * 255.0).round() as u8;
                    let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), alpha, LWA_ALPHA);
                }
            }
        }
    }

    fn settings_visible(&self) -> bool {
        !self.settings_hwnd.0.is_null() && unsafe { IsWindowVisible(self.settings_hwnd).as_bool() }
    }

    fn compute_hidden(&self, cfg: &Config, connected: bool, now: Instant) -> bool {
        let stale = now.duration_since(self.last_data_at) > Duration::from_secs(3);
        self.forced_hidden
            || (cfg.autohide && !self.settings_visible() && now > self.visible_until && (!connected || stale))
    }

    fn request_paint(&mut self) {
        self.repaint_pending = false;
        self.last_paint_at = Instant::now();
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    fn on_data(&mut self) {
        let now = Instant::now();
        let (latest, connected) = {
            let g = self.shared.lock().unwrap();
            (g.latest, g.connected)
        };
        let cur_bits = latest.map(|s| s.elapsed_bits);
        let prev_connected = self.last_connected;
        let advanced = cur_bits.is_some() && cur_bits != self.last_bits;
        let values_changed = latest.is_some_and(|s| self.last_sample.is_none_or(|p| telemetry_changed(&p, &s)));
        if advanced {
            self.last_data_at = now;
        }
        if connected && !prev_connected {
            self.connected_since = Some(now);
        }
        if !connected && prev_connected {
            if self.connected_since.is_some_and(|t| now.duration_since(t) >= Duration::from_secs(2)) {
                self.visible_until = now + Duration::from_secs(3);
            }
            self.connected_since = None;
        }
        self.last_sample = latest;
        self.last_bits = cur_bits;
        self.last_connected = connected;

        let cfg = *self.cfg.lock().unwrap();
        let desired_hidden = self.compute_hidden(&cfg, connected, now);
        let was_hidden = self.is_hidden;
        self.sync_window_styles(desired_hidden, &cfg);
        if !desired_hidden && (was_hidden || (connected && !prev_connected)) {
            unsafe {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        self.is_hidden = desired_hidden;
        if desired_hidden {
            return;
        }
        // Only repaint when state/data actually changed; frozen elapsed = 0 repaints.
        if !advanced && connected == prev_connected && !was_hidden {
            return;
        }
        let min_interval = if values_changed || !connected || was_hidden {
            Duration::from_millis(33) // 30 fps
        } else {
            Duration::from_millis(66) // 15 fps steady
        };
        let since = now.duration_since(self.last_paint_at);
        if since >= min_interval {
            self.request_paint();
        } else if !self.repaint_pending {
            self.repaint_pending = true;
            let wait_ms = (min_interval - since).as_millis().max(1) as u32;
            unsafe { SetTimer(self.hwnd, TIMER_REPAINT, wait_ms, None) };
        }
    }

    fn on_housekeep(&mut self) {
        let now = Instant::now();
        // 1 s live-reload for config + custom BMPs
        if self.cfg_check.elapsed() >= Duration::from_secs(1) {
            self.cfg_check = now;
            let mt = std::fs::metadata(config_path()).and_then(|m| m.modified()).ok();
            if mt != self.cfg_mtime {
                self.cfg_mtime = mt;
                let c = load_config();
                let mut cur = self.cfg.lock().unwrap();
                let changed = c.locked != cur.locked
                    || c.scale_idx != cur.scale_idx
                    || c.autohide != cur.autohide
                    || c.opacity != cur.opacity
                    || c.bg_dim != cur.bg_dim
                    || c.outline != cur.outline
                    || c.show_pct != cur.show_pct
                    || c.borders != cur.borders
                    || c.steer_deg != cur.steer_deg
                    || c.mph != cur.mph
                    || c.filtered != cur.filtered
                    || c.ffb_clip != cur.ffb_clip;
                if changed {
                    let scale_changed = c.scale_idx != cur.scale_idx;
                    cur.locked = c.locked;
                    cur.scale_idx = c.scale_idx;
                    cur.autohide = c.autohide;
                    cur.opacity = c.opacity;
                    cur.bg_dim = c.bg_dim;
                    cur.outline = c.outline;
                    cur.show_pct = c.show_pct;
                    cur.borders = c.borders;
                    cur.steer_deg = c.steer_deg;
                    cur.mph = c.mph;
                    cur.filtered = c.filtered;
                    cur.ffb_clip = c.ffb_clip;
                    self.applied_cfg = *cur;
                    let snapshot = *cur;
                    drop(cur);
                    self.visible_until = now + Duration::from_secs(3);
                    if self.settings_visible() {
                        sync_controls(self.settings_hwnd, &snapshot);
                    }
                    if scale_changed {
                        self.apply_size_and_dpi();
                    }
                    self.sync_window_styles(false, &snapshot);
                    self.is_hidden = false;
                    self.request_paint();
                }
            }
            let wmt = std::fs::metadata(wheel_path()).and_then(|m| m.modified()).ok();
            if wmt != self.wheel_mtime {
                self.wheel_mtime = wmt;
                self.renderer.set_wheel(load_wheel_bmp(&wheel_path()).unwrap_or_else(embedded_wheel));
                if !self.is_hidden {
                    self.request_paint();
                }
            }
            let bmt = std::fs::metadata(bg_path()).and_then(|m| m.modified()).ok();
            if bmt != self.bg_mtime {
                self.bg_mtime = bmt;
                self.renderer.set_bg(load_bg_bmp(&bg_path()));
                if !self.is_hidden {
                    self.request_paint();
                }
            }
        }

        let connected = self.shared.lock().unwrap().connected;
        let cfg = *self.cfg.lock().unwrap();
        let desired_hidden = self.compute_hidden(&cfg, connected, now);
        let was_hidden = self.is_hidden;
        self.sync_window_styles(desired_hidden, &cfg);
        self.is_hidden = desired_hidden;
        if !desired_hidden && was_hidden {
            self.request_paint();
        }
        // Keep pill above borderless LMU and un-minimize after Win+D without stealing focus.
        if !desired_hidden && !self.settings_visible() {
            unsafe {
                if IsIconic(self.hwnd).as_bool() {
                    let prev_fg = GetForegroundWindow();
                    let _ = ShowWindow(self.hwnd, SW_RESTORE);
                    if !prev_fg.0.is_null() && prev_fg != self.hwnd {
                        force_foreground(prev_fg);
                    }
                }
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    fn reset_position(&mut self) {
        let mut wa = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mut wr = RECT::default();
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut wa as *mut RECT).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
            let _ = GetWindowRect(self.hwnd, &mut wr);
            let pw = (wr.right - wr.left).max(1);
            let ph = (wr.bottom - wr.top).max(1);
            let x = wa.left + ((wa.right - wa.left) - pw) / 2;
            let y = (wa.bottom - ph - 40).max(wa.top + 20);
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let c = *self.cfg.lock().unwrap();
        self.forced_hidden = false;
        self.visible_until = Instant::now() + Duration::from_secs(5);
        self.sync_window_styles(false, &c);
        self.is_hidden = false;
        self.save_current_pos();
        self.request_paint();
    }

    fn on_settings_changed(&mut self) {
        let c = *self.cfg.lock().unwrap();
        let scale_changed = c.scale_idx != self.applied_cfg.scale_idx;
        self.applied_cfg = c;
        self.visible_until = Instant::now() + Duration::from_secs(3);
        if scale_changed {
            self.apply_size_and_dpi();
        }
        self.sync_window_styles(false, &c);
        self.is_hidden = false;
        self.save_current_pos();
        self.request_paint();
    }

    fn on_paint(&mut self) {
        let mut ps = PAINTSTRUCT::default();
        unsafe { BeginPaint(self.hwnd, &mut ps) };
        if !self.is_hidden {
            let (latest, connected, learned_peak) = {
                let g = self.shared.lock().unwrap();
                self.history_buf.clear();
                self.history_buf.extend(g.history.iter().copied());
                (g.latest, g.connected, g.learned_peak_rpm)
            };
            let cfg = *self.cfg.lock().unwrap();
            self.renderer.render(self.hwnd, &cfg, &self.history_buf, latest, connected, learned_peak);
        }
        unsafe { let _ = EndPaint(self.hwnd, &ps); }
    }

    fn quit(&mut self) {
        self.save_current_pos();
        delete_tray_icon(self.tray_hwnd);
        unsafe { PostQuitMessage(0) };
    }
}

unsafe extern "system" fn pill_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if !ptr.is_null() {
        let app = &mut *ptr;
        match msg {
            WM_PAINT => {
                app.on_paint();
                return LRESULT(0);
            }
            WM_APP_DATA => {
                app.on_data();
                return LRESULT(0);
            }
            WM_TIMER => {
                if wparam.0 == TIMER_HOUSEKEEP {
                    app.on_housekeep();
                } else if wparam.0 == TIMER_REPAINT {
                    let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, TIMER_REPAINT);
                    if !app.is_hidden {
                        app.request_paint();
                    } else {
                        app.repaint_pending = false;
                    }
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                if !app.cfg.lock().unwrap().locked {
                    let _ = ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
                }
                return LRESULT(0);
            }
            WM_EXITSIZEMOVE => {
                app.save_current_pos();
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                app.apply_size_and_dpi();
                if !app.is_hidden {
                    app.request_paint();
                }
                return LRESULT(0);
            }
            WM_SETTINGS_CHANGED => {
                app.on_settings_changed();
                return LRESULT(0);
            }
            WM_SETTINGS_CLOSED => {
                app.visible_until = Instant::now() + Duration::from_secs(3);
                return LRESULT(0);
            }
            WM_SETTINGS_RESET_POS => {
                app.reset_position();
                return LRESULT(0);
            }
            WM_TRAY_OPEN_SETTINGS => {
                app.forced_hidden = false;
                app.visible_until = Instant::now() + Duration::from_secs(10);
                let cfg = *app.cfg.lock().unwrap();
                app.sync_window_styles(false, &cfg);
                app.is_hidden = false;
                app.request_paint();
                show_settings_window(app.settings_hwnd, &cfg);
                return LRESULT(0);
            }
            WM_TRAY_TOGGLE_SHOW => {
                let cfg = *app.cfg.lock().unwrap();
                if app.forced_hidden || app.is_hidden {
                    app.forced_hidden = false;
                    app.visible_until = Instant::now() + Duration::from_secs(10);
                    app.sync_window_styles(false, &cfg);
                    app.is_hidden = false;
                    let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    app.request_paint();
                } else {
                    app.forced_hidden = true;
                    app.sync_window_styles(true, &cfg);
                    app.is_hidden = true;
                }
                return LRESULT(0);
            }
            WM_TRAY_QUIT => {
                app.quit();
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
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

fn main() {
    kill_other_instances();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let cfg = load_config();
    let cfg_arc = Arc::new(Mutex::new(cfg));
    let shared = Arc::new(Mutex::new(Shared::default()));

    let wheel_img = load_wheel_bmp(&wheel_path()).unwrap_or_else(embedded_wheel);
    let bg_img = load_bg_bmp(&bg_path());
    let renderer = Renderer::new(wheel_img, bg_img).expect("Direct2D init failed");

    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(pill_proc),
            hIcon: logo_icon(32),
            lpszClassName: w!("LMU_OSD_Pill"),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mut ex = WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE;
        if cfg.locked {
            ex |= WS_EX_TRANSPARENT;
        }
        let pos = cfg.pos.unwrap_or([100.0, 100.0]);
        let hwnd = CreateWindowExW(
            ex,
            w!("LMU_OSD_Pill"),
            w!("LMU-OSD"),
            WS_POPUP,
            pos[0].round() as i32,
            pos[1].round() as i32,
            BASE_SIZE[0] as i32,
            BASE_SIZE[1] as i32,
            None,
            None,
            None,
            None,
        )
        .expect("pill window creation failed");

        PILL_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        let tray_hwnd = create_tray_window(hwnd);
        let settings_hwnd = create_settings_window(hwnd, cfg_arc.clone());

        let now = Instant::now();
        let mut state = Box::new(AppState {
            hwnd,
            tray_hwnd,
            settings_hwnd,
            cfg: cfg_arc,
            applied_cfg: cfg,
            shared: shared.clone(),
            renderer,
            history_buf: Vec::with_capacity(HISTORY),
            last_sample: None,
            last_bits: None,
            last_connected: false,
            is_hidden: false,
            forced_hidden: false,
            applied_pct: u32::MAX,
            visible_until: now + Duration::from_secs(3),
            connected_since: None,
            last_data_at: now,
            last_paint_at: now - Duration::from_secs(1),
            repaint_pending: false,
            cfg_check: now,
            cfg_mtime: std::fs::metadata(config_path()).and_then(|m| m.modified()).ok(),
            wheel_mtime: std::fs::metadata(wheel_path()).and_then(|m| m.modified()).ok(),
            bg_mtime: std::fs::metadata(bg_path()).and_then(|m| m.modified()).ok(),
        });

        state.apply_size_and_dpi();
        state.sync_window_styles(false, &cfg);
        let state_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(hwnd, None, false);
        show_settings_window(settings_hwnd, &cfg);
        SetTimer(hwnd, TIMER_HOUSEKEEP, 250, None);

        std::thread::spawn(move || reader(shared, &PILL_HWND));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        drop(Box::from_raw(state_ptr));
    }
}
