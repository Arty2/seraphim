//! Overlay windows (PLAN.md §5 "Identify").
//!
//! Identify shows each monitor's number in a large square in its top-left corner, its
//! nickname and model beside it, and a border around the screen's edge, until it's turned
//! off: topmost, click-through, never activated, and hidden from capture. A screen staged to
//! stop duplicating still shows the desktop it copies, so its label adds a small map of the
//! arrangement it will join, its own place filled.

use std::sync::Once;

use seraphim_core::model::IRect;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLIP_DEFAULT_PRECIS, CreateFontW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET,
    DEFAULT_QUALITY, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    DeleteObject, DrawTextW, Ellipse, EndPaint, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, FillRect,
    FrameRect, GetStockObject, GetTextMetricsW, HDC, NULL_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    PS_SOLID, Polygon, SelectObject, SetBkMode, SetTextColor, TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetClientRect,
    GetMessageW, GetWindowLongPtrW, KillTimer, LWA_ALPHA, MSG, PM_NOREMOVE, PeekMessageW,
    PostThreadMessageW, RegisterClassExW, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes, SetTimer,
    SetWindowDisplayAffinity, SetWindowLongPtrW, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WM_PAINT,
    WM_QUIT, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

/// Square size at 100 % scale, logical px.
const BOX: i32 = 180;
const MARGIN: i32 = 40;
/// The label window's width in squares: the number's square, then room for the names.
const LABEL_WIDTH: i32 = 4;
/// The border's thickness at 100 % scale, logical px: plain to see at the edge, thin
/// enough not to hide what's under it.
const BORDER: i32 = 8;
/// The names' background, Seraphim's dark grey.
const PANEL: COLORREF = COLORREF(0x001C_1C1C);
const GREY: COLORREF = COLORREF(0x00A8_A8A8);
/// Accent #33b1ff (Carbon Cyan 40) as COLORREF (0x00BBGGRR).
const ACCENT: COLORREF = COLORREF(0x00FF_B133);
const WHITE: COLORREF = COLORREF(0x00FF_FFFF);
/// An audience screen's number box and border: Carbon red 60 (#da1e28).
const AUDIENCE_RED: COLORREF = COLORREF(0x0028_1EDA);
/// The other screens' fill on an arrangement map: a step lighter than the panel.
const MAP_OTHER: COLORREF = COLORREF(0x0034_3434);
/// An arrangement map's height, in squares: tall enough for a few rows of screens to read,
/// short enough to stay a label in the corner.
const MAP_HEIGHT_PCT: i32 = 150;

/// One monitor to label.
#[derive(Debug, Clone)]
pub struct Label {
    pub number: u32,
    /// The nickname, or the model when there's none.
    pub title: String,
    /// Up to three smaller lines under it, as the screen's tile has them: model, size,
    /// port and graphics card; resolution, refresh rate and scale; color.
    pub lines: Vec<String>,
    /// The primary display: a star before the title.
    pub primary: bool,
    /// A screen the audience sees: its number box and border red, and its mark before
    /// the title.
    pub audience: bool,
    /// Desktop rectangle, physical pixels.
    pub rect: IRect,
    pub scale_pct: u16,
    /// How many labels are on the same desktop before it: screens that duplicate one
    /// another show them all. The first has the border around the screen too.
    pub nth: i32,
    /// For a screen staged to stop duplicating: every screen that would extend (number,
    /// desktop rectangle), drawn as a map under the label with this one filled.
    pub map: Option<Vec<(u32, IRect)>>,
}

/// The numbers on show; dropping it takes them down.
pub struct Identify {
    /// The thread that owns the windows, to post its quit to.
    thread: u32,
}

impl std::fmt::Debug for Identify {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identify").finish_non_exhaustive()
    }
}

impl Drop for Identify {
    fn drop(&mut self) {
        // SAFETY: posts to a thread id; a thread that has ended just makes this fail.
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

/// Shows the numbers on their own thread until the returned handle is dropped. Returns
/// once the thread is ready to be stopped; `None` if it couldn't start.
pub fn identify(labels: Vec<Label>) -> Option<Identify> {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("identify".into())
        .spawn(move || {
            // A thread has a message queue only once it asks for one: made here, before its
            // id goes out, so a quit posted at once (the handle dropped) waits in it.
            let mut msg = MSG::default();
            // SAFETY: `msg` is valid for writing; nothing is taken off the queue.
            let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
            // SAFETY: reads this thread's own id.
            let _ = tx.send(unsafe { GetCurrentThreadId() });
            run_identify(&labels);
        });
    if let Err(e) = spawned {
        tracing::error!("identify thread: {e}");
        return None;
    }
    rx.recv().ok().map(|thread| Identify { thread })
}

/// A label's height, its square `size` pixels: the square's, and the map's below it.
fn label_height(size: i32, map: bool) -> i32 {
    size + if map { size * MAP_HEIGHT_PCT / 100 } else { 0 }
}

/// Where the `nth` of `count` labels on the screen at `rect` goes, inside it: beside the
/// ones before it while there's room, then in the next row (rows as tall as a label with
/// its map when any there is `mapped`). All are smaller than their size at `scale_pct` on
/// a screen without room for them, so none runs onto the next screen.
fn place(rect: IRect, scale_pct: u16, nth: i32, count: i32, mapped: bool) -> IRect {
    let scale = i32::from(scale_pct.max(100));
    let margin = MARGIN * scale / 100;
    let columns = |size: i32| ((rect.w - margin) / (size * LABEL_WIDTH + margin)).max(1);
    let widest = (BOX * scale / 100).min((rect.w - 2 * margin) / LABEL_WIDTH);
    let size = (1..=widest)
        .rev()
        .find(|&size| {
            let rows = (count - 1).max(0) / columns(size) + 1;
            margin + rows * (label_height(size, mapped) + margin) <= rect.h
        })
        .unwrap_or(1);
    let (w, row, columns) = (
        size * LABEL_WIDTH,
        label_height(size, mapped),
        columns(size),
    );
    IRect::new(
        rect.x + margin + nth % columns * (w + margin),
        rect.y + margin + nth / columns * (row + margin),
        w,
        row,
    )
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
        let ex =
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        for l in labels {
            let mapped = labels.iter().any(|o| o.rect == l.rect && o.map.is_some());
            let count = labels.iter().filter(|o| o.rect == l.rect).count();
            let count = i32::try_from(count).unwrap_or(i32::MAX);
            let at = place(l.rect, l.scale_pct, l.nth, count, mapped);
            // The border: four thin strips along the screen's edges (user data 0).
            if l.nth == 0 {
                // A red border for an audience screen (user data 1), else the accent.
                let colour = isize::from(l.audience);
                let t = BORDER * i32::from(l.scale_pct.max(100)) / 100;
                let r = l.rect;
                for (x, y, w, h) in [
                    (r.x, r.y, r.w, t),
                    (r.x, r.bottom() - t, r.w, t),
                    (r.x, r.y, t, r.h),
                    (r.right() - t, r.y, t, r.h),
                ] {
                    let Ok(strip) = CreateWindowExW(
                        ex,
                        w!("SeraphimIdentify"),
                        w!("Seraphim identify"),
                        WS_POPUP,
                        x,
                        y,
                        w,
                        h,
                        None,
                        None,
                        Some(instance.into()),
                        None,
                    ) else {
                        continue;
                    };
                    SetWindowLongPtrW(strip, GWLP_USERDATA, colour);
                    let _ = SetLayeredWindowAttributes(strip, COLORREF(0), 240, LWA_ALPHA);
                    let _ = SetWindowDisplayAffinity(strip, WDA_EXCLUDEFROMCAPTURE);
                    let _ = ShowWindow(strip, SW_SHOWNOACTIVATE);
                    windows.push(strip);
                }
            }
            let Ok(hwnd) = CreateWindowExW(
                ex,
                w!("SeraphimIdentify"),
                w!("Seraphim identify"),
                WS_POPUP,
                at.x,
                at.y,
                // The number's square, then the names beside it; the map below.
                at.w,
                label_height(at.w / LABEL_WIDTH, l.map.is_some()),
                None,
                None,
                Some(instance.into()),
                None,
            ) else {
                continue;
            };
            // The label to paint; `labels` outlives every window (destroyed below).
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, std::ptr::from_ref(l) as isize);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 240, LWA_ALPHA);
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            windows.push(hwnd);
        }
        // Until the handle posts WM_QUIT (GetMessage then returns false). A quit posted
        // before this loop started waits in the queue, so none is missed.
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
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
        let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        if data == 0 || data == 1 {
            // A border strip: the accent, or red for an audience screen.
            let brush = CreateSolidBrush(if data == 1 { AUDIENCE_RED } else { ACCENT });
            FillRect(hdc, &rc, brush);
            let _ = DeleteObject(brush.into());
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        // SAFETY: set in `run_identify` to a `Label` that outlives the window.
        let label = &*(data as *const Label);
        let accent = CreateSolidBrush(if label.audience { AUDIENCE_RED } else { ACCENT });
        let side = (rc.right - rc.left) / LABEL_WIDTH;
        if let Some(screens) = &label.map {
            paint_map(
                hdc,
                RECT {
                    top: rc.top + side,
                    ..rc
                },
                side,
                label.number,
                screens,
            );
        }
        let rc = RECT {
            bottom: rc.top + side,
            ..rc
        };
        let square = RECT {
            right: rc.left + side,
            ..rc
        };
        FillRect(hdc, &square, accent);
        let _ = DeleteObject(accent.into());
        let panel_brush = CreateSolidBrush(PANEL);
        let mut panel = RECT {
            left: square.right,
            ..rc
        };
        FillRect(hdc, &panel, panel_brush);
        let _ = DeleteObject(panel_brush.into());
        SetBkMode(hdc, TRANSPARENT);

        let font = |height: i32, weight: i32| {
            CreateFontW(
                -height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                DEFAULT_QUALITY,
                FF_DONTCARE.0 as u32,
                w!("Segoe UI Variable Display"),
            )
        };
        let big = font(side * 62 / 100, FW_SEMIBOLD.0 as i32);
        let old = SelectObject(hdc, big.into());
        SetTextColor(hdc, WHITE);
        let mut number: Vec<u16> = label.number.to_string().encode_utf16().collect();
        let mut sq = square;
        DrawTextW(
            hdc,
            &mut number,
            &mut sq,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        // The names: the mark and the title over the smaller lines, left-aligned in the
        // panel, as the tile shows them.
        let pad = side / 8;
        panel.left += pad;
        panel.right -= pad / 2;
        let title_font = font(side * TITLE_PCT / 100, FW_SEMIBOLD.0 as i32);
        SelectObject(hdc, title_font.into());
        let mut title_rect = RECT {
            top: rc.top + side * 8 / 100,
            bottom: rc.top + side * 36 / 100,
            ..panel
        };
        // The mark before the title, drawn as the canvas draws it above a tile: a star
        // for the primary, a red ring round a disc for an audience screen, and round
        // the star when it's both. Level with the title's capitals.
        if label.primary || label.audience {
            let mut tm = TEXTMETRICW::default();
            let _ = GetTextMetricsW(hdc, &mut tm);
            let em = side * TITLE_PCT / 100;
            let cap_mid = title_rect.top + tm.tmAscent - em * CAP_PCT / 200;
            let d = side * MARK_PCT / 100;
            paint_mark(
                hdc,
                RECT {
                    left: title_rect.left,
                    top: cap_mid - d / 2,
                    right: title_rect.left + d,
                    bottom: cap_mid - d / 2 + d,
                },
                label.primary,
                label.audience,
            );
            title_rect.left += d + side * MARK_GAP_PCT / 100;
        }
        let mut title: Vec<u16> = label.title.encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut title,
            &mut title_rect,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        let sub_font = font(side * 13 / 100, FW_NORMAL.0 as i32);
        SelectObject(hdc, sub_font.into());
        SetTextColor(hdc, GREY);
        for (i, line) in label.lines.iter().take(3).enumerate() {
            let top = rc.top + side * (40 + 19 * i as i32) / 100;
            let mut sub_rect = RECT {
                top,
                bottom: top + side * 18 / 100,
                ..panel
            };
            let mut sub: Vec<u16> = line.encode_utf16().collect();
            DrawTextW(
                hdc,
                &mut sub,
                &mut sub_rect,
                DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        SelectObject(hdc, old);
        for f in [big, title_font, sub_font] {
            let _ = DeleteObject(f.into());
        }
        let _ = EndPaint(hwnd, &ps);
    }
    LRESULT(0)
}

/// The title's size, as a share of the number's square, %.
const TITLE_PCT: i32 = 22;
/// A capital letter's height in Segoe UI, as a share of the font's size, %.
const CAP_PCT: i32 = 70;
/// The mark before the title, and the room after it, as shares of the square, %.
const MARK_PCT: i32 = 17;
const MARK_GAP_PCT: i32 = 5;

/// The audience ring's line, as a share of the mark's side: about the canvas's 1.5 px
/// ring on its 18 px mark.
const RING_SHARE: f32 = 12.0;

/// A five-pointed star's corners, point up, its tips on a circle of `r` round `(cx, cy)`.
fn star_points(cx: f32, cy: f32, r: f32) -> [POINT; 10] {
    /// A regular star's inner corners, as a share of its tips' radius.
    const INNER: f32 = 0.382;
    std::array::from_fn(|i| {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rr = if i % 2 == 0 { r } else { r * INNER };
        POINT {
            x: (cx + rr * a.cos()).round() as i32,
            y: (cy + rr * a.sin()).round() as i32,
        }
    })
}

/// Paints the primary / audience mark into `rc` (a square), as the app's canvas does.
///
/// # Safety
/// `hdc` is a device context being painted (between `BeginPaint` and `EndPaint`).
unsafe fn paint_mark(hdc: HDC, rc: RECT, primary: bool, audience: bool) {
    // SAFETY: GDI calls on the caller's painting `hdc`; the pens and brushes made here
    // are deselected and deleted before returning.
    unsafe {
        let d = (rc.right - rc.left) as f32;
        let (cx, cy) = (rc.left as f32 + d / 2.0, rc.top as f32 + d / 2.0);
        let colour = if audience { AUDIENCE_RED } else { WHITE };
        let ring = (d / RING_SHARE).round().max(1.0) as i32;
        let pen = CreatePen(PS_SOLID, 1, colour);
        let brush = CreateSolidBrush(colour);
        let old_pen = SelectObject(hdc, pen.into());
        let old_brush = SelectObject(hdc, brush.into());
        // Inside the ring, a gap as wide as its line.
        let inner = if audience {
            d / 2.0 - 2.0 * ring as f32
        } else {
            d / 2.0
        };
        if primary {
            let _ = Polygon(hdc, &star_points(cx, cy, inner));
        } else {
            let r = inner.round() as i32;
            let (x, y) = (cx.round() as i32, cy.round() as i32);
            let _ = Ellipse(hdc, x - r, y - r, x + r, y + r);
        }
        if audience {
            let ring_pen = CreatePen(PS_SOLID, ring, colour);
            SelectObject(hdc, ring_pen.into());
            SelectObject(hdc, GetStockObject(NULL_BRUSH));
            let h = ring / 2;
            let _ = Ellipse(hdc, rc.left + h, rc.top + h, rc.right - h, rc.bottom - h);
            SelectObject(hdc, pen.into());
            let _ = DeleteObject(ring_pen.into());
        }
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(pen.into());
    }
}

/// Paints the arrangement `screens` would make, fitted into `area` on the panel's grey:
/// `own` filled in the accent, the others a lighter grey, each with its number.
///
/// # Safety
/// `hdc` is a device context being painted (between `BeginPaint` and `EndPaint`).
unsafe fn paint_map(hdc: HDC, area: RECT, side: i32, own: u32, screens: &[(u32, IRect)]) {
    // SAFETY: GDI calls on the caller's painting `hdc`; every object made here is
    // deselected and deleted before returning.
    unsafe {
        let panel = CreateSolidBrush(PANEL);
        FillRect(hdc, &area, panel);
        let _ = DeleteObject(panel.into());
        let to_rect = |r: [i32; 4]| RECT {
            left: r[0],
            top: r[1],
            right: r[2],
            bottom: r[3],
        };
        let inner = [area.left, area.top, area.right, area.bottom];
        let pad = side / 8;
        let Some(fitted) = fit_map(screens, inner, pad) else {
            return;
        };
        let accent = CreateSolidBrush(ACCENT);
        let other = CreateSolidBrush(MAP_OTHER);
        let edge = CreateSolidBrush(GREY);
        let font = CreateFontW(
            -(side * 30 / 100),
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
        for (number, r) in fitted {
            let mut rect = to_rect(r);
            let mine = number == own;
            FillRect(hdc, &rect, if mine { accent } else { other });
            FrameRect(hdc, &rect, if mine { accent } else { edge });
            SetTextColor(hdc, if mine { WHITE } else { GREY });
            let mut text: Vec<u16> = number.to_string().encode_utf16().collect();
            DrawTextW(
                hdc,
                &mut text,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        SelectObject(hdc, old);
        for o in [accent, other, edge] {
            let _ = DeleteObject(o.into());
        }
        let _ = DeleteObject(font.into());
    }
}

/// Scales `screens` (desktop pixels) to fit `area` (`[left, top, right, bottom]`) less
/// `pad` on every side, centred, keeping their proportions; each rectangle loses a pixel
/// at its right and bottom so neighbours stay apart. None when there's nothing to fit.
fn fit_map(screens: &[(u32, IRect)], area: [i32; 4], pad: i32) -> Option<Vec<(u32, [i32; 4])>> {
    let left = screens.iter().map(|(_, r)| r.x).min()?;
    let top = screens.iter().map(|(_, r)| r.y).min()?;
    let right = screens.iter().map(|(_, r)| r.right()).max()?;
    let bottom = screens.iter().map(|(_, r)| r.bottom()).max()?;
    let (bw, bh) = (f64::from(right - left), f64::from(bottom - top));
    let aw = f64::from(area[2] - area[0] - 2 * pad);
    let ah = f64::from(area[3] - area[1] - 2 * pad);
    if bw <= 0.0 || bh <= 0.0 || aw <= 0.0 || ah <= 0.0 {
        return None;
    }
    let k = (aw / bw).min(ah / bh);
    let ox = f64::from(area[0]) + (f64::from(area[2] - area[0]) - bw * k) / 2.0;
    let oy = f64::from(area[1]) + (f64::from(area[3] - area[1]) - bh * k) / 2.0;
    let at = |v: i32, o: f64, from: i32| (o + f64::from(v - from) * k).round() as i32;
    Some(
        screens
            .iter()
            .map(|(n, r)| {
                (
                    *n,
                    [
                        at(r.x, ox, left),
                        at(r.y, oy, top),
                        at(r.right(), ox, left) - 1,
                        at(r.bottom(), oy, top) - 1,
                    ],
                )
            })
            .collect(),
    )
}

/// A blackout (PLAN.md §5 "Blackout"): one black window over a monitor; also a mask's
/// bars (black, or white).
///
/// Clicks pass through it, it's never activated, and it's hidden from capture, so
/// Seraphim's preview still shows what's underneath. Dropping the handle removes it; it
/// never outlives the app.
pub struct Blackout {
    hwnd: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Posted with `wparam` 1 to show, 0 to hide (Task Manager open).
const WM_BLACKOUT_SHOW: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 3;
/// Posted to fade: `wparam` the opacity to reach (0–255), `lparam` over how many ms.
const WM_BLACKOUT_FADE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 5;
/// Posted to paint it white (`wparam` 1) or black (0), in place.
const WM_BLACKOUT_COLOR: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 6;
/// The fade's timer, and how often it steps: about a frame at 60 Hz.
const FADE_TIMER: usize = 2;
const FADE_STEP_MS: u32 = 16;

/// A fade under way on this thread's blackout window.
#[derive(Clone, Copy)]
struct Fade {
    from: u8,
    to: u8,
    start: std::time::Instant,
    ms: u32,
}

thread_local! {
    /// The window's opacity now, and its fade, if one is under way.
    static OPACITY: std::cell::Cell<(u8, Option<Fade>)> = const { std::cell::Cell::new((255, None)) };
}

impl Blackout {
    /// Opens it, black and opaque.
    pub fn open(rect: IRect) -> std::io::Result<Self> {
        Self::open_at(rect, 255)
    }

    /// Opens it at `opacity` (0 to fade in from nothing).
    pub fn open_at(rect: IRect, opacity: u8) -> std::io::Result<Self> {
        Self::open_with(rect, opacity, false)
    }

    /// Opens it at `opacity`, white or black: a mask's bars, which can fade in.
    pub fn open_colored(rect: IRect, opacity: u8, white: bool) -> std::io::Result<Self> {
        Self::open_with(rect, opacity, white)
    }

    fn open_with(rect: IRect, opacity: u8, white: bool) -> std::io::Result<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("blackout".into())
            .spawn(move || {
                OPACITY.with(|o| o.set((opacity, None)));
                let hwnd = create_blackout(rect, opacity, white);
                let _ = tx.send(hwnd.map(|h| h.0 as isize));
                if hwnd.is_some() {
                    let mut msg = MSG::default();
                    // SAFETY: this thread's message loop.
                    unsafe {
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            DispatchMessageW(&msg);
                        }
                    }
                }
            })?;
        let hwnd = rx
            .recv()
            .ok()
            .flatten()
            .ok_or_else(|| std::io::Error::other("blackout window not created"))?;
        Ok(Self {
            hwnd,
            thread: Some(thread),
        })
    }

    /// Its window, to keep it just below Seraphim ([`crate::shell::place_below`]).
    pub fn hwnd(&self) -> crate::Hwnd {
        crate::Hwnd(self.hwnd)
    }

    /// Fades to `opacity` (0 clear, 255 black) over `ms`, smoothly, on its own thread.
    pub fn fade(&self, opacity: u8, ms: u32) {
        use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
        // SAFETY: posting to our own window; harmless if it has gone.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_BLACKOUT_FADE,
                WPARAM(usize::from(opacity)),
                LPARAM(ms as isize),
            )
        };
    }

    /// Paints it white or black where it is, as a mask's bars change color.
    ///
    /// No new window opens, so nothing needs restacking.
    pub fn set_white(&self, white: bool) {
        use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
        // SAFETY: posting to our own window; harmless if it has gone.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_BLACKOUT_COLOR,
                WPARAM(usize::from(white)),
                LPARAM(0),
            )
        };
    }

    /// Hides or shows it again without closing it.
    pub fn set_visible(&self, visible: bool) {
        use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
        // SAFETY: posting to our own window; harmless if it has gone.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_BLACKOUT_SHOW,
                WPARAM(usize::from(visible)),
                LPARAM(0),
            )
        };
    }
}

impl Drop for Blackout {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        // SAFETY: as in `set_visible`.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn create_blackout(rect: IRect, opacity: u8, white: bool) -> Option<HWND> {
    use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, HBRUSH, WHITE_BRUSH};
    static REGISTER: Once = Once::new();
    let class_name = if white {
        w!("SeraphimBlackoutWhite")
    } else {
        w!("SeraphimBlackout")
    };
    // SAFETY: class registration and window creation on this thread.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        REGISTER.call_once(|| {
            // Two classes, one per color: the background brush paints the window.
            for (name, brush) in [
                (w!("SeraphimBlackout"), BLACK_BRUSH),
                (w!("SeraphimBlackoutWhite"), WHITE_BRUSH),
            ] {
                let class = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(blackout_proc),
                    hInstance: instance.into(),
                    hbrBackground: HBRUSH(GetStockObject(brush).0),
                    lpszClassName: name,
                    ..Default::default()
                };
                RegisterClassExW(&class);
            }
        });
        let hwnd = CreateWindowExW(
            // Not topmost: Seraphim keeps it just below itself, and other apps can still
            // come above it.
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("Seraphim blackout"),
            WS_POPUP,
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .inspect_err(|e| tracing::error!("blackout window: {e}"))
        .ok()?;
        // Its color, read when it paints (and changed in place, `set_white`).
        let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, isize::from(white));
        // Layered + transparent is what lets clicks through; black at `opacity`.
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), opacity, LWA_ALPHA);
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(hwnd)
    }
}

extern "system" fn blackout_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, HBRUSH, InvalidateRect, WHITE_BRUSH};
    use windows::Win32::UI::WindowsAndMessaging::{
        PostQuitMessage, SW_HIDE, WM_DESTROY, WM_ERASEBKGND,
    };
    match msg {
        WM_BLACKOUT_COLOR => {
            // SAFETY: our own window: its color, then a repaint.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, wparam.0.min(1) as isize);
                let _ = InvalidateRect(Some(hwnd), None, true);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            // SAFETY: the DC the message brings, and our own window.
            unsafe {
                let white = GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 1;
                let brush = GetStockObject(if white { WHITE_BRUSH } else { BLACK_BRUSH });
                let mut r = RECT::default();
                let _ = GetClientRect(hwnd, &mut r);
                FillRect(HDC(wparam.0 as *mut std::ffi::c_void), &r, HBRUSH(brush.0))
            };
            LRESULT(1)
        }
        WM_BLACKOUT_SHOW => {
            let cmd = if wparam.0 == 1 {
                SW_SHOWNOACTIVATE
            } else {
                SW_HIDE
            };
            // SAFETY: our own window.
            let _ = unsafe { ShowWindow(hwnd, cmd) };
            LRESULT(0)
        }
        WM_BLACKOUT_FADE => {
            let to = wparam.0.min(255) as u8;
            let ms = lparam.0.max(0) as u32;
            OPACITY.with(|o| {
                let (now, _) = o.get();
                o.set((
                    now,
                    Some(Fade {
                        from: now,
                        to,
                        start: std::time::Instant::now(),
                        ms: ms.max(1),
                    }),
                ));
            });
            // SAFETY: a timer on our own window, killed when the fade ends.
            unsafe { SetTimer(Some(hwnd), FADE_TIMER, FADE_STEP_MS, None) };
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == FADE_TIMER => {
            let (alpha, done) = OPACITY.with(|o| {
                let (_, fade) = o.get();
                let Some(f) = fade else {
                    return (o.get().0, true);
                };
                let t = (f.start.elapsed().as_millis() as f32 / f.ms as f32).min(1.0);
                // Smoothstep, as the volume fades: gentle at both ends.
                let e = t * t * (3.0 - 2.0 * t);
                let a =
                    (f32::from(f.from) + (f32::from(f.to) - f32::from(f.from)) * e).round() as u8;
                let done = t >= 1.0;
                o.set((a, if done { None } else { fade }));
                (a, done)
            });
            // SAFETY: our own layered window, and its timer.
            unsafe {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
                if done {
                    let _ = KillTimer(Some(hwnd), FADE_TIMER);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: ends this thread's loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling (WM_CLOSE → DestroyWindow, background erase).
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Whether Task Manager has a window open (blackouts step aside while it does).
pub fn task_manager_open() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    // SAFETY: plain Win32 call.
    unsafe { FindWindowW(w!("TaskManagerWindow"), None) }.is_ok_and(|h| !h.is_invalid())
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for Blackout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Blackout").finish_non_exhaustive()
    }
}

/// The seam line of two joined monitors, on one screen's edge.
///
/// A thin strip of white and black dashes (one or the other stands out on any picture),
/// click-through, never activated and hidden from capture. Dropping it takes it down.
pub struct SeamLine {
    hwnd: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for SeamLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SeamLine").finish_non_exhaustive()
    }
}

/// The seam's dashes, pixels along the line: long enough to read as dashes from across a
/// room, short enough to show the line's whole length.
const SEAM_DASH: i32 = 12;

impl SeamLine {
    /// Shows the strip over `rect` (desktop pixels; a few pixels wide or tall).
    ///
    /// # Errors
    /// When its thread can't start or its window can't be made.
    pub fn open(rect: IRect) -> std::io::Result<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("seam".into())
            .spawn(move || {
                let hwnd = create_seam(rect);
                let _ = tx.send(hwnd.map(|h| h.0 as isize));
                if hwnd.is_some() {
                    let mut msg = MSG::default();
                    // SAFETY: this thread's message loop.
                    unsafe {
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            DispatchMessageW(&msg);
                        }
                    }
                }
            })?;
        match rx.recv().ok().flatten() {
            Some(hwnd) => Ok(Self {
                hwnd,
                thread: Some(thread),
            }),
            None => {
                let _ = thread.join();
                Err(std::io::Error::other("seam window not created"))
            }
        }
    }

    /// Its window, to stack it among the other overlays.
    pub fn hwnd(&self) -> crate::Hwnd {
        crate::Hwnd(self.hwnd)
    }
}

impl Drop for SeamLine {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        // SAFETY: posting to our own window; harmless if it's already gone.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn create_seam(rect: IRect) -> Option<HWND> {
    static REGISTER: Once = Once::new();
    // SAFETY: class registration and window creation on this thread.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        REGISTER.call_once(|| {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(seam_proc),
                hInstance: instance.into(),
                lpszClassName: w!("SeraphimSeam"),
                ..Default::default()
            };
            RegisterClassExW(&class);
        });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("SeraphimSeam"),
            w!("Seraphim seam"),
            WS_POPUP,
            rect.x,
            rect.y,
            rect.w.max(1),
            rect.h.max(1),
            None,
            None,
            Some(instance.into()),
            None,
        )
        .inspect_err(|e| tracing::error!(error = %e, "seam window"))
        .ok()?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(hwnd)
    }
}

extern "system" fn seam_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{PostQuitMessage, WM_DESTROY};
    match msg {
        WM_PAINT => {
            // SAFETY: standard WM_PAINT on our own window; brushes deleted after use.
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let white = CreateSolidBrush(WHITE);
                let black = CreateSolidBrush(COLORREF(0));
                let vertical = rc.bottom - rc.top >= rc.right - rc.left;
                let len = if vertical { rc.bottom } else { rc.right };
                let mut at = 0;
                let mut light = true;
                while at < len {
                    let end = (at + SEAM_DASH).min(len);
                    let dash = if vertical {
                        RECT {
                            top: at,
                            bottom: end,
                            ..rc
                        }
                    } else {
                        RECT {
                            left: at,
                            right: end,
                            ..rc
                        }
                    };
                    FillRect(hdc, &dash, if light { white } else { black });
                    light = !light;
                    at = end;
                }
                let _ = DeleteObject(white.into());
                let _ = DeleteObject(black.into());
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling (WM_CLOSE destroys the window).
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fitted_map_stays_inside_its_area_and_keeps_neighbours_apart() {
        // A wide screen, a portrait one left of it and higher, a laptop below.
        let screens = [
            (1, IRect::new(0, 0, 3840, 2160)),
            (2, IRect::new(-1440, -200, 1440, 2560)),
            (3, IRect::new(800, 2160, 2256, 1504)),
        ];
        let area = [10, 200, 730, 470];
        let pad = 22;
        let fitted = fit_map(&screens, area, pad).expect("screens to fit");
        for (_, r) in &fitted {
            assert!(
                r[0] >= area[0] + pad && r[2] <= area[2] - pad,
                "{r:?} wider than area"
            );
            assert!(
                r[1] >= area[1] + pad && r[3] <= area[3] - pad,
                "{r:?} taller than area"
            );
            assert!(r[0] < r[2] && r[1] < r[3], "{r:?} empty");
        }
        let at = |n: u32| fitted.iter().find(|(m, _)| *m == n).unwrap().1;
        // Touching on the desktop, a gap on the map; the arrangement keeps its order.
        assert!(at(2)[2] < at(1)[0]);
        assert!(at(1)[3] < at(3)[1]);
        assert!(at(2)[1] < at(1)[1]);
    }

    #[test]
    fn a_label_stays_on_its_own_screen() {
        // A portrait screen at 150 %: narrower than a label at its full size.
        let portrait = IRect::new(-1080, 0, 1080, 1920);
        let at = place(portrait, 150, 0, 1, false);
        assert!(at.x > portrait.x && at.right() < portrait.right(), "{at:?}");
        // One with room has its full size.
        let wide = IRect::new(0, 0, 3840, 2160);
        assert_eq!(place(wide, 100, 0, 1, false).w, BOX * LABEL_WIDTH);
    }

    #[test]
    fn labels_of_duplicates_share_the_screen_without_overlapping() {
        let screen = IRect::new(0, 0, 1920, 1080);
        for scale in [100, 150] {
            for mapped in [false, true] {
                let labels = [0, 1, 2].map(|n| place(screen, scale, n, 3, mapped));
                for at in labels {
                    assert!(at.right() <= screen.right(), "{scale} %: {at:?}");
                    assert!(at.bottom() <= screen.bottom(), "{scale} %: {at:?}");
                }
                for (a, b) in [(0, 1), (0, 2), (1, 2)] {
                    let shared = labels[a].intersect(&labels[b]);
                    assert_eq!(shared, None, "{scale} %: {labels:?}");
                }
            }
        }
    }

    #[test]
    fn nothing_to_fit_draws_no_map() {
        assert_eq!(fit_map(&[], [0, 0, 100, 100], 4), None);
        assert_eq!(
            fit_map(&[(1, IRect::new(0, 0, 10, 10))], [0, 0, 8, 8], 4),
            None
        );
    }
}
