use std::sync::atomic::{AtomicIsize, Ordering};

use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::Threading::{AttachThreadInput, GetCurrentThreadId},
        UI::{
            Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW},
            WindowsAndMessaging::{
                AppendMenuW, BringWindowToTop, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW,
                DefWindowProcW, DestroyMenu, DestroyWindow, GetCursorPos, GetForegroundWindow,
                GetWindowThreadProcessId, LoadIconW, PostMessageW, RegisterClassW, SetForegroundWindow,
                ShowWindow, TrackPopupMenuEx, HICON, IDI_APPLICATION, MF_STRING, SW_SHOWNA, TPM_BOTTOMALIGN,
                TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CONTEXTMENU, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
                WM_USER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    },
};

pub const WM_TRAY_OPEN_SETTINGS: u32 = WM_APP + 10;
pub const WM_TRAY_TOGGLE_SHOW: u32 = WM_APP + 11;
pub const WM_TRAY_QUIT: u32 = WM_APP + 12;

const LOGO_ICO: &[u8] = include_bytes!("../assets/logo.ico");

static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);

/// Bring a window to the foreground even when another app owns the foreground.
pub unsafe fn force_foreground(hwnd: HWND) {
    let fg = GetForegroundWindow();
    let fg_thread = if fg.0.is_null() { 0 } else { GetWindowThreadProcessId(fg, None) };
    let me = GetCurrentThreadId();
    let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
    let _ = BringWindowToTop(hwnd);
    let _ = SetForegroundWindow(hwnd);
    if attached {
        let _ = AttachThreadInput(me, fg_thread, false);
    }
}

/// Extract best-matching entry slice from a multi-size .ico (ICONDIR + ICONDIRENTRY[]).
fn ico_entry(ico: &[u8], target_px: i32) -> Option<&[u8]> {
    if ico.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if count == 0 || ico.len() < 6 + count * 16 {
        return None;
    }
    let mut best: Option<(i32, usize, usize)> = None;
    for i in 0..count {
        let e = 6 + i * 16;
        let w = if ico[e] == 0 { 256 } else { ico[e] as i32 };
        let len = u32::from_le_bytes(ico[e + 8..e + 12].try_into().ok()?) as usize;
        let off = u32::from_le_bytes(ico[e + 12..e + 16].try_into().ok()?) as usize;
        if off.checked_add(len)? > ico.len() {
            continue;
        }
        let diff = (w - target_px).abs();
        if best.is_none_or(|(bd, _, _)| diff < bd) {
            best = Some((diff, off, len));
        }
    }
    best.map(|(_, off, len)| &ico[off..off + len])
}

/// Tray/window icon from the embedded multi-size ICO (Windows decodes/scales it).
pub fn logo_icon(px: i32) -> HICON {
    let entry = ico_entry(LOGO_ICO, px).unwrap_or(LOGO_ICO);
    unsafe {
        CreateIconFromResourceEx(entry, true, 0x0003_0000, px, px, windows::Win32::UI::WindowsAndMessaging::LR_DEFAULTCOLOR)
            .unwrap_or_else(|_| LoadIconW(None, IDI_APPLICATION).unwrap_or_default())
    }
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_USER + 100 {
        let send = |m: u32| {
            let h = TARGET_HWND.load(Ordering::Relaxed);
            if h != 0 {
                let _ = PostMessageW(HWND(h as *mut _), m, WPARAM(0), LPARAM(0));
            }
        };
        match (lparam.0 & 0xffff) as u32 {
            WM_LBUTTONUP => send(WM_TRAY_TOGGLE_SHOW),
            WM_RBUTTONUP | WM_CONTEXTMENU => {
                if let Ok(menu) = CreatePopupMenu() {
                    let _ = AppendMenuW(menu, MF_STRING, 1001, w!("Settings"));
                    let _ = AppendMenuW(menu, MF_STRING, 1002, w!("Show / Hide"));
                    let _ = AppendMenuW(menu, MF_STRING, 1003, w!("Quit"));
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    force_foreground(hwnd);
                    let cmd = TrackPopupMenuEx(
                        menu,
                        (TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
                        pt.x,
                        pt.y,
                        hwnd,
                        None,
                    )
                    .0;
                    let _ = DestroyMenu(menu);
                    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
                    match cmd {
                        1001 => send(WM_TRAY_OPEN_SETTINGS),
                        1002 => send(WM_TRAY_TOGGLE_SHOW),
                        1003 => send(WM_TRAY_QUIT),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn create_tray_window(pill_hwnd: HWND) -> HWND {
    TARGET_HWND.store(pill_hwnd.0 as isize, Ordering::Relaxed);
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_proc),
            lpszClassName: w!("LMU_OSD_Tray"),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("LMU_OSD_Tray"),
            w!("LMU_OSD_Tray"),
            WS_POPUP,
            -32000,
            -32000,
            1,
            1,
            None,
            None,
            None,
            None,
        ) else {
            return HWND::default();
        };
        let _ = ShowWindow(hwnd, SW_SHOWNA);
        let mut tip = [0u16; 128];
        for (i, c) in "LMU-OSD".encode_utf16().enumerate() {
            tip[i] = c;
        }
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_USER + 100,
            hIcon: logo_icon(32),
            szTip: tip,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        hwnd
    }
}

pub fn delete_tray_icon(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        let _ = DestroyWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_logo_decodes_to_tray_icon() {
        assert!(!logo_icon(32).0.is_null());
    }
}
