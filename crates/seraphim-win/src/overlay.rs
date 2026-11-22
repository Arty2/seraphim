//! Overlay windows (PLAN.md §5 "Identify"). Identify shows each monitor's number in a
//! large square in its top-left corner for two seconds: topmost, click-through, never
//! activated, and hidden from capture.

use std::sync::Once;

use seraphim_core::model::IRect;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET,
    DEFAULT_QUALITY, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint,
    FF_DONTCARE, FW_SEMIBOLD, FillRect, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetClientRect,
    GetMessageW, GetWindowLongPtrW, KillTimer, LWA_ALPHA, MSG, RegisterClassExW, SW_SHOWNOACTIVATE,
    SetLayeredWindowAttributes, SetTimer, SetWindowDisplayAffinity, SetWindowLongPtrW, ShowWindow,
    WDA_EXCLUDEFROMCAPTURE, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

const IDENTIFY_MS: u32 = 2000;
/// Square size at 100 % scale, logical px.
const BOX: i32 = 180;
const MARGIN: i32 = 40;
/// Accent #4589ff as COLORREF (0x00BBGGRR).
const ACCENT: COLORREF = COLORREF(0x00FF_8945);
const WHITE: COLORREF = COLORREF(0x00FF_FFFF);

/// One monitor to label.
#[derive(Debug, Clone, Copy)]
pub struct Label {
    pub number: u32,
    /// Desktop rectangle, physical pixels.
    pub rect: IRect,
    pub scale_pct: u16,
}

/// Shows the numbers for two seconds on a short-lived thread. Returns at once.
pub fn identify(labels: Vec<Label>) {
    let spawned = std::thread::Builder::new()
        .name("identify".into())
        .spawn(move || run_identify(&labels));
    if let Err(e) = spawned {
        tracing::error!("identify thread: {e}");
    }
}

fn run_identify(labels: &[Label]) {
    static REGISTER: Once = Once::new();
    // SAFETY: window class registration, window creation and the message loop all happen
    // on this thread; the windows are destroyed before it ends.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        REGISTER.call_once(|| {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(identify_proc),
                hInstance: instance.into(),
                lpszClassName: w!("SeraphimIdentify"),
                ..Default::default()
            };
            RegisterClassExW(&class);
        });

        let mut windows = Vec::new();
        for l in labels {
            let size = BOX * i32::from(l.scale_pct.max(100)) / 100;
            let margin = MARGIN * i32::from(l.scale_pct.max(100)) / 100;
            let Ok(hwnd) = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED,
                w!("SeraphimIdentify"),
                w!("Seraphim identify"),
                WS_POPUP,
                l.rect.x + margin,
                l.rect.y + margin,
                size,
                size,
                None,
                None,
                Some(instance.into()),
                None,
            ) else {
                continue;
            };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, l.number as isize);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 240, LWA_ALPHA);
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            windows.push(hwnd);
        }
        let Some(&first) = windows.first() else {
            return;
        };
        SetTimer(Some(first), 1, IDENTIFY_MS, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER && msg.hwnd == first {
                let _ = KillTimer(Some(first), 1);
                break;
            }
            DispatchMessageW(&msg);
        }
        for hwnd in windows {
            let _ = DestroyWindow(hwnd);
        }
    }
}

extern "system" fn identify_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg != WM_PAINT {
        // SAFETY: default handling.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: standard WM_PAINT handling on our own window; every GDI object created is
    // deselected and deleted before returning.
    unsafe {
        let number = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let brush = CreateSolidBrush(ACCENT);
        FillRect(hdc, &rc, brush);
        let _ = DeleteObject(brush.into());

        let font = CreateFontW(
            -(rc.bottom - rc.top) * 62 / 100,
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            DEFAULT_QUALITY,
            FF_DONTCARE.0 as u32,
            w!("Segoe UI Variable Display"),
        );
        let old = SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, WHITE);
        let mut text: Vec<u16> = number.to_string().encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut text,
            &mut rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
        let _ = EndPaint(hwnd, &ps);
    }
    LRESULT(0)
}
