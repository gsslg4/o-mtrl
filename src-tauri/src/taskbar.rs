#[cfg(windows)]
pub fn compute_pill_rect(pill_w_logical: i32, pill_h_logical: i32, scale: f64) -> Option<(i32, i32, u32, u32)> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, GetWindowRect, IsWindowVisible,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let pill_w = ((pill_w_logical as f64) * scale).round() as i32;
    let pill_h = ((pill_h_logical as f64) * scale).round() as i32;

    unsafe {
        let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null_mut());
        if tray.is_null() || IsWindowVisible(tray) == 0 {
            return None;
        }
        let mut tray_rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(tray, &mut tray_rect) == 0 {
            return None;
        }
        let notify = FindWindowExW(tray, null_mut(), wide("TrayNotifyWnd").as_ptr(), null_mut());
        let mut notify_left = tray_rect.right - (220.0 * scale) as i32;
        if !notify.is_null() {
            let mut notify_rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if GetWindowRect(notify, &mut notify_rect) != 0 && notify_rect.left > tray_rect.left + pill_w {
                notify_left = notify_rect.left;
            }
        }
        let bar_h = tray_rect.bottom - tray_rect.top;
        if bar_h < pill_h {
            return None;
        }
        let x = notify_left - pill_w - (10.0 * scale) as i32;
        let y = tray_rect.top + (bar_h - pill_h) / 2;
        Some((x, y, pill_w as u32, pill_h as u32))
    }
}

#[cfg(not(windows))]
pub fn compute_pill_rect(_pill_w: i32, _pill_h: i32, _scale: f64) -> Option<(i32, i32, u32, u32)> {
    None
}
