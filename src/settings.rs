use std::sync::{Arc, Mutex};

use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE},
            Gdi::{
                CreateFontW, CreateSolidBrush, SetBkColor, SetTextColor, HBRUSH, HDC, HFONT,
                CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DEFAULT_QUALITY, FF_DONTCARE,
                OUT_DEFAULT_PRECIS,
            },
        },
        UI::{
            Controls::{
                InitCommonControlsEx, SetWindowTheme, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX,
                TBM_SETPOS, TBM_SETRANGE, TBS_HORZ, TBS_NOTICKS, TRACKBAR_CLASSW,
            },
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, GetDlgItem,
                GetWindowLongPtrW, PostMessageW, RegisterClassW, SendMessageW, SetWindowLongPtrW,
                SetWindowTextW, ShowWindow, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX,
                BS_AUTORADIOBUTTON, BS_PUSHBUTTON, GWLP_USERDATA, HMENU, SW_HIDE, SW_SHOW, WM_APP,
                WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_HSCROLL, WM_SETFONT,
                WNDCLASSW, WS_CAPTION, WS_CHILD, WS_EX_TOPMOST, WS_GROUP, WS_OVERLAPPED,
                WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
            },
        },
    },
};

use lmu_osd::Config;

use crate::tray::{force_foreground, logo_icon, WM_TRAY_QUIT};

pub const WM_SETTINGS_CHANGED: u32 = WM_APP + 20;
pub const WM_SETTINGS_CLOSED: u32 = WM_APP + 21;
pub const WM_SETTINGS_RESET_POS: u32 = WM_APP + 22;
const TBM_GETPOS: u32 = 0x0400; // WM_USER (omitted from windows 0.58 Controls)
const DARK_BG: COLORREF = COLORREF(0x0020_2020);
const DARK_FG: COLORREF = COLORREF(0x00F0_F0F0);

const ID_SCALE_0: i32 = 201;
const ID_SCALE_1: i32 = 202;
const ID_SCALE_2: i32 = 203;
const ID_OPACITY_LBL: i32 = 204;
const ID_OPACITY_SLD: i32 = 205;
const ID_BGDIM_LBL: i32 = 206;
const ID_BGDIM_SLD: i32 = 207;
const ID_OUTLINE: i32 = 208;
const ID_SHOW_PCT: i32 = 209;
const ID_BORDERS: i32 = 210;
const ID_LOCKED: i32 = 211;
const ID_AUTOHIDE: i32 = 212;
const ID_QUIT: i32 = 213;
const ID_STEER_LBL: i32 = 214;
const ID_STEER_SLD: i32 = 215;
const ID_MPH: i32 = 216;
const ID_FILTERED: i32 = 217;
const ID_FFB_CLIP: i32 = 218;
const ID_RESET_POS: i32 = 219;

struct SettingsState {
    pill_hwnd: HWND,
    cfg: Arc<Mutex<Config>>,
    bg_brush: HBRUSH,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn make_font(dpi: u32, pt: i32, bold: bool) -> HFONT {
    let height = -((pt * dpi as i32) / 72);
    CreateFontW(
        height,
        0,
        0,
        0,
        if bold { 700 } else { 400 },
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        DEFAULT_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        w!("Segoe UI"),
    )
}

unsafe extern "system" fn settings_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const SettingsState;
    match msg {
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN if !ptr.is_null() => {
            let st = &*ptr;
            let hdc = HDC(wparam.0 as *mut _);
            SetTextColor(hdc, DARK_FG);
            SetBkColor(hdc, DARK_BG);
            return LRESULT(st.bg_brush.0 as isize);
        }
        WM_COMMAND if !ptr.is_null() => {
            let st = &*ptr;
            let id = (wparam.0 & 0xffff) as i32;
            let checked = |cid: i32| -> bool {
                let h = GetDlgItem(hwnd, cid).unwrap_or_default();
                SendMessageW(h, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1
            };
            let mut changed = true;
            match id {
                ID_SCALE_0 => st.cfg.lock().unwrap().scale_idx = 0,
                ID_SCALE_1 => st.cfg.lock().unwrap().scale_idx = 1,
                ID_SCALE_2 => st.cfg.lock().unwrap().scale_idx = 2,
                ID_OUTLINE => st.cfg.lock().unwrap().outline = checked(ID_OUTLINE),
                ID_SHOW_PCT => st.cfg.lock().unwrap().show_pct = checked(ID_SHOW_PCT),
                ID_BORDERS => st.cfg.lock().unwrap().borders = checked(ID_BORDERS),
                ID_MPH => st.cfg.lock().unwrap().mph = checked(ID_MPH),
                ID_FILTERED => st.cfg.lock().unwrap().filtered = checked(ID_FILTERED),
                ID_FFB_CLIP => st.cfg.lock().unwrap().ffb_clip = checked(ID_FFB_CLIP),
                ID_LOCKED => st.cfg.lock().unwrap().locked = checked(ID_LOCKED),
                ID_AUTOHIDE => st.cfg.lock().unwrap().autohide = checked(ID_AUTOHIDE),
                ID_RESET_POS => {
                    let _ = PostMessageW(st.pill_hwnd, WM_SETTINGS_RESET_POS, WPARAM(0), LPARAM(0));
                    return LRESULT(0);
                }
                ID_QUIT => {
                    let _ = PostMessageW(st.pill_hwnd, WM_TRAY_QUIT, WPARAM(0), LPARAM(0));
                    return LRESULT(0);
                }
                _ => changed = false,
            }
            if changed {
                let _ = PostMessageW(st.pill_hwnd, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        WM_HSCROLL if !ptr.is_null() => {
            let st = &*ptr;
            let src = HWND(lparam.0 as *mut _);
            let op_h = GetDlgItem(hwnd, ID_OPACITY_SLD).unwrap_or_default();
            let bg_h = GetDlgItem(hwnd, ID_BGDIM_SLD).unwrap_or_default();
            let st_h = GetDlgItem(hwnd, ID_STEER_SLD).unwrap_or_default();
            if src == op_h {
                let v = (SendMessageW(op_h, TBM_GETPOS, WPARAM(0), LPARAM(0)).0 as u32).clamp(30, 100);
                st.cfg.lock().unwrap().opacity = v;
                if let Ok(lbl) = GetDlgItem(hwnd, ID_OPACITY_LBL) {
                    let t = wide(&format!("Opacity: {v}%"));
                    let _ = SetWindowTextW(lbl, PCWSTR(t.as_ptr()));
                }
                let _ = PostMessageW(st.pill_hwnd, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
            } else if src == bg_h {
                let v = (SendMessageW(bg_h, TBM_GETPOS, WPARAM(0), LPARAM(0)).0 as u32).clamp(0, 90);
                st.cfg.lock().unwrap().bg_dim = v;
                if let Ok(lbl) = GetDlgItem(hwnd, ID_BGDIM_LBL) {
                    let t = wide(&format!("Background dim: {v}%"));
                    let _ = SetWindowTextW(lbl, PCWSTR(t.as_ptr()));
                }
                let _ = PostMessageW(st.pill_hwnd, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
            } else if src == st_h {
                let v = (SendMessageW(st_h, TBM_GETPOS, WPARAM(0), LPARAM(0)).0 as u32).clamp(180, 900);
                st.cfg.lock().unwrap().steer_deg = v;
                if let Ok(lbl) = GetDlgItem(hwnd, ID_STEER_LBL) {
                    let t = wide(&format!("Steering lock fallback: {v}°"));
                    let _ = SetWindowTextW(lbl, PCWSTR(t.as_ptr()));
                }
                let _ = PostMessageW(st.pill_hwnd, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        WM_CLOSE if !ptr.is_null() => {
            let st = &*ptr;
            let _ = ShowWindow(hwnd, SW_HIDE);
            let _ = PostMessageW(st.pill_hwnd, WM_SETTINGS_CLOSED, WPARAM(0), LPARAM(0));
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn create_settings_window(pill_hwnd: HWND, cfg: Arc<Mutex<Config>>) -> HWND {
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        let bg_brush = CreateSolidBrush(DARK_BG);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(settings_proc),
            hIcon: logo_icon(32),
            hbrBackground: bg_brush,
            lpszClassName: w!("LMU_OSD_Settings"),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("LMU_OSD_Settings"),
            w!("LMU-OSD Settings"),
            style,
            120,
            240,
            400,
            460,
            None,
            None,
            None,
            None,
        ) else {
            return HWND::default();
        };

        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );

        let dpi = GetDpiForWindow(hwnd).max(96);
        let s = |v: i32| -> i32 { (v * dpi as i32 + 48) / 96 };

        let mut wr = RECT { left: 0, top: 0, right: s(370), bottom: s(562) };
        let _ = AdjustWindowRectExForDpi(&mut wr, style, false, WS_EX_TOPMOST, dpi);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd,
            HWND::default(),
            0,
            0,
            wr.right - wr.left,
            wr.bottom - wr.top,
            windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
        );

        let font_body = make_font(dpi, 10, false);
        let font_bold = make_font(dpi, 10, true);
        let font_small = make_font(dpi, 9, false);

        let state = Box::new(SettingsState { pill_hwnd, cfg: cfg.clone(), bg_brush });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);

        let add = |class: PCWSTR, text: &str, st_flags: u32, x: i32, y: i32, w_: i32, h: i32, id: i32, font: HFONT, theme: Option<PCWSTR>| {
            let wt = wide(text);
            if let Ok(ch) = CreateWindowExW(
                Default::default(),
                class,
                PCWSTR(wt.as_ptr()),
                windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | st_flags),
                s(x),
                s(y),
                s(w_),
                s(h),
                hwnd,
                HMENU(id as isize as *mut _),
                None,
                None,
            ) {
                SendMessageW(ch, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
                if let Some(th) = theme {
                    let _ = SetWindowTheme(ch, th, w!(""));
                }
            }
        };

        let no_theme = Some(w!(""));
        let dark_btn = Some(w!("DarkMode_Explorer"));

        let mut y = 12;
        add(w!("STATIC"), "Display", 0, 16, y, 330, 20, 0, font_bold, None);
        y += 24;
        add(w!("STATIC"), "Size:", 0, 16, y + 2, 46, 20, 0, font_body, None);
        add(w!("BUTTON"), "Small", BS_AUTORADIOBUTTON as u32 | WS_GROUP.0 | WS_TABSTOP.0, 68, y, 72, 22, ID_SCALE_0, font_body, no_theme);
        add(w!("BUTTON"), "Normal", BS_AUTORADIOBUTTON as u32, 146, y, 80, 22, ID_SCALE_1, font_body, no_theme);
        add(w!("BUTTON"), "Large", BS_AUTORADIOBUTTON as u32, 232, y, 72, 22, ID_SCALE_2, font_body, no_theme);
        y += 30;

        add(w!("STATIC"), "Opacity: 100%", 0, 16, y, 330, 18, ID_OPACITY_LBL, font_body, None);
        y += 20;
        add(TRACKBAR_CLASSW, "", TBS_HORZ | TBS_NOTICKS | WS_TABSTOP.0, 14, y, 340, 28, ID_OPACITY_SLD, font_body, dark_btn);
        y += 32;

        add(w!("STATIC"), "Background dim: 60%", 0, 16, y, 330, 18, ID_BGDIM_LBL, font_body, None);
        y += 20;
        add(TRACKBAR_CLASSW, "", TBS_HORZ | TBS_NOTICKS | WS_TABSTOP.0, 14, y, 340, 28, ID_BGDIM_SLD, font_body, dark_btn);
        y += 32;

        add(w!("STATIC"), "Steering lock fallback: 540°", 0, 16, y, 330, 18, ID_STEER_LBL, font_body, None);
        y += 20;
        add(TRACKBAR_CLASSW, "", TBS_HORZ | TBS_NOTICKS | WS_TABSTOP.0, 14, y, 340, 28, ID_STEER_SLD, font_body, dark_btn);
        y += 32;

        add(w!("BUTTON"), "Text outline (over background)", BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 16, y, 330, 22, ID_OUTLINE, font_body, no_theme);
        y += 24;
        add(w!("BUTTON"), "Show pedal %", BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 16, y, 330, 22, ID_SHOW_PCT, font_body, no_theme);
        y += 24;
        add(w!("BUTTON"), "Panel borders", BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 16, y, 330, 22, ID_BORDERS, font_body, no_theme);
        y += 24;
        add(w!("BUTTON"), "Speed in mph", BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 16, y, 330, 22, ID_MPH, font_body, no_theme);
        y += 24;
        add(w!("BUTTON"), "Filtered trace (TC/ABS)", BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 16, y, 330, 22, ID_FILTERED, font_body, no_theme);
        y += 24;
        add(w!("BUTTON"), "FFB clip dot", BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 16, y, 330, 22, ID_FFB_CLIP, font_body, no_theme);
        y += 32;

        add(w!("STATIC"), "Behavior", 0, 16, y, 330, 20, 0, font_bold, None);
        y += 22;
        add(w!("BUTTON"), "Locked (click-through)", BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 16, y, 330, 22, ID_LOCKED, font_body, no_theme);
        y += 24;
        add(w!("BUTTON"), "Auto-hide when off-track", BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 16, y, 330, 22, ID_AUTOHIDE, font_body, no_theme);
        y += 32;

        add(w!("STATIC"), "Images", 0, 16, y, 330, 20, 0, font_bold, None);
        y += 20;
        add(
            w!("STATIC"),
            "Drop bg.bmp (BMP, ~4.3:1, top-center) and wheel.bmp (32-bit, square, centered, transparent) beside the exe. Live in ~1s; delete = default.",
            0,
            16,
            y,
            338,
            46,
            0,
            font_small,
            None,
        );
        y += 52;

        add(w!("BUTTON"), "Reset position", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 16, y, 120, 28, ID_RESET_POS, font_body, dark_btn);
        add(w!("BUTTON"), "Quit overlay", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 148, y, 110, 28, ID_QUIT, font_body, dark_btn);

        if let Ok(op_h) = GetDlgItem(hwnd, ID_OPACITY_SLD) {
            SendMessageW(op_h, TBM_SETRANGE, WPARAM(1), LPARAM((100isize << 16) | 30));
        }
        if let Ok(bg_h) = GetDlgItem(hwnd, ID_BGDIM_SLD) {
            SendMessageW(bg_h, TBM_SETRANGE, WPARAM(1), LPARAM(90isize << 16));
        }
        if let Ok(st_h) = GetDlgItem(hwnd, ID_STEER_SLD) {
            SendMessageW(st_h, TBM_SETRANGE, WPARAM(1), LPARAM((900isize << 16) | 180));
        }

        let snapshot = *cfg.lock().unwrap();
        sync_controls(hwnd, &snapshot);
        hwnd
    }
}

pub fn sync_controls(hwnd: HWND, cfg: &Config) {
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let set_chk = |id: i32, on: bool| {
            if let Ok(h) = GetDlgItem(hwnd, id) {
                SendMessageW(h, BM_SETCHECK, WPARAM(usize::from(on)), LPARAM(0));
            }
        };
        set_chk(ID_SCALE_0, cfg.scale_idx == 0);
        set_chk(ID_SCALE_1, cfg.scale_idx == 1);
        set_chk(ID_SCALE_2, cfg.scale_idx == 2);
        set_chk(ID_OUTLINE, cfg.outline);
        set_chk(ID_SHOW_PCT, cfg.show_pct);
        set_chk(ID_BORDERS, cfg.borders);
        set_chk(ID_MPH, cfg.mph);
        set_chk(ID_FILTERED, cfg.filtered);
        set_chk(ID_FFB_CLIP, cfg.ffb_clip);
        set_chk(ID_LOCKED, cfg.locked);
        set_chk(ID_AUTOHIDE, cfg.autohide);
        if let Ok(h) = GetDlgItem(hwnd, ID_OPACITY_SLD) {
            SendMessageW(h, TBM_SETPOS, WPARAM(1), LPARAM(cfg.opacity as isize));
        }
        if let Ok(h) = GetDlgItem(hwnd, ID_OPACITY_LBL) {
            let t = wide(&format!("Opacity: {}%", cfg.opacity));
            let _ = SetWindowTextW(h, PCWSTR(t.as_ptr()));
        }
        if let Ok(h) = GetDlgItem(hwnd, ID_BGDIM_SLD) {
            SendMessageW(h, TBM_SETPOS, WPARAM(1), LPARAM(cfg.bg_dim as isize));
        }
        if let Ok(h) = GetDlgItem(hwnd, ID_BGDIM_LBL) {
            let t = wide(&format!("Background dim: {}%", cfg.bg_dim));
            let _ = SetWindowTextW(h, PCWSTR(t.as_ptr()));
        }
        if let Ok(h) = GetDlgItem(hwnd, ID_STEER_SLD) {
            SendMessageW(h, TBM_SETPOS, WPARAM(1), LPARAM(cfg.steer_deg as isize));
        }
        if let Ok(h) = GetDlgItem(hwnd, ID_STEER_LBL) {
            let t = wide(&format!("Steering lock fallback: {}°", cfg.steer_deg));
            let _ = SetWindowTextW(h, PCWSTR(t.as_ptr()));
        }
    }
}

pub fn show_settings_window(hwnd: HWND, cfg: &Config) {
    if hwnd.0.is_null() {
        return;
    }
    sync_controls(hwnd, cfg);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        force_foreground(hwnd);
    }
}
