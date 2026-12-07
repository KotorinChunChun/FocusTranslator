//! 即時コピーの結果を、カーソル近くに短時間だけ表示する。
use crate::copy_shortcuts::Kind;
use std::cell::Cell;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetMonitorInfoW, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const WIDTH: i32 = 250;
const HEIGHT: i32 = 38;
const TIMER: usize = 1;
const DURATION_MS: u32 = 1200;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Feedback {
    Copied(Kind),
    NoTarget,
    Failed,
}

impl Feedback {
    fn message(self) -> &'static str {
        match self {
            Self::Copied(Kind::Text) => "文字をコピーしました",
            Self::Copied(Kind::Image) => "画像をコピーしました",
            Self::NoTarget => "コピー対象が見つかりません",
            Self::Failed => "コピーできませんでした",
        }
    }

    fn accent(self) -> COLORREF {
        match self {
            Self::Copied(_) => COLORREF(0x00BA_AA_40),
            Self::NoTarget | Self::Failed => COLORREF(0x0048_B2_F0),
        }
    }
}

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static RESULT: Cell<Feedback> = const { Cell::new(Feedback::NoTarget) };
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
}

fn popup_position(point: POINT, work: RECT) -> POINT {
    let x = point.x + 18;
    let y = point.y + 21;
    let x = if x + WIDTH > work.right {
        point.x - WIDTH - 16
    } else {
        x
    };
    let y = if y + HEIGHT > work.bottom {
        point.y - HEIGHT - 16
    } else {
        y
    };
    POINT {
        x: x.clamp(work.left, work.left.max(work.right - WIDTH)),
        y: y.clamp(work.top, work.top.max(work.bottom - HEIGHT)),
    }
}

pub fn show(instance: HINSTANCE, point: POINT, result: Feedback) {
    hide();
    let class = w!("FocusTranslatorCopyFeedback");
    REGISTERED.with(|registered| {
        if !registered.get() {
            let window_class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            };
            registered.set(unsafe { RegisterClassW(&window_class) } != 0);
        }
    });
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let position = if unsafe { GetMonitorInfoW(monitor, &mut info).as_bool() } {
        popup_position(point, info.rcWork)
    } else {
        POINT {
            x: point.x + 18,
            y: point.y + 21,
        }
    };
    let caption = crate::util::to_wide(result.message());
    RESULT.with(|value| value.set(result));
    unsafe {
        let Ok(window) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class,
            PCWSTR(caption.as_ptr()),
            WS_POPUP,
            position.x,
            position.y,
            WIDTH,
            HEIGHT,
            None,
            None,
            Some(instance),
            None,
        ) else {
            return;
        };
        WINDOW.with(|slot| slot.set(window));
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), 245, LWA_ALPHA);
        let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
        if SetTimer(Some(window), TIMER, DURATION_MS, None) == 0 {
            hide();
            return;
        }
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
    }
}

pub fn hide() {
    let window = WINDOW.with(|slot| slot.replace(HWND::default()));
    if !window.is_invalid() {
        unsafe {
            let _ = KillTimer(Some(window), TIMER);
            let _ = DestroyWindow(window);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == TIMER => {
            hide();
            LRESULT(0)
        }
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_PAINT => {
            let result = RESULT.with(|value| value.get());
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut rect = RECT::default();
                let _ = GetClientRect(hwnd, &mut rect);
                let bg = CreateSolidBrush(COLORREF(0x0030_2820));
                let stripe = CreateSolidBrush(result.accent());
                FillRect(dc, &rect, bg);
                FillRect(dc, &RECT { right: 5, ..rect }, stripe);
                let _ = DeleteObject(bg.into());
                let _ = DeleteObject(stripe.into());
                let font = crate::ui_helpers::make_font(16, false);
                let previous = SelectObject(dc, HGDIOBJ(font.0));
                let _ = SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(0x00FF_FFFF));
                let mut text = result.message().encode_utf16().collect::<Vec<_>>();
                rect.left += 18;
                DrawTextW(
                    dc,
                    &mut text,
                    &mut rect,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                SelectObject(dc, previous);
                let _ = DeleteObject(font.into());
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn instant_copy_feedback_stays_inside_monitor_work_area() {
        let work = RECT {
            left: -1280,
            top: 0,
            right: 0,
            bottom: 720,
        };
        let pos = popup_position(POINT { x: -3, y: 716 }, work);
        assert!(pos.x >= work.left && pos.x + WIDTH <= work.right);
        assert!(pos.y >= work.top && pos.y + HEIGHT <= work.bottom);
        assert!(pos.x + WIDTH < -3 && pos.y + HEIGHT < 716);
    }
}
