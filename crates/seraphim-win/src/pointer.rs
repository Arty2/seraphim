//! The user's arrow pointer's colours, read from its picture
//! ([`seraphim_core::pointer::colours_of`]), for the arrows Seraphim draws in its place.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use seraphim_core::pointer::{CursorPixel, PointerColours, colours_of};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetIconInfo, HICON, ICONINFO, IDC_ARROW, LoadCursorW,
};

/// Set while Find My Mouse has blanked every pointer shape: the arrow then reads as
/// clear, so the colours last read stand.
static HIDDEN: AtomicBool = AtomicBool::new(false);
/// The colours last read while the pointer was shown.
static LAST: Mutex<Option<PointerColours>> = Mutex::new(None);

/// The arrow pointer's colours now: black inside white
/// ([`PointerColours::default`]) when they can't be read.
///
/// Reads the pointer's picture (a few kilobytes of GDI calls); call it every second or
/// two, not every frame.
pub fn colours() -> PointerColours {
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !HIDDEN.load(Ordering::Relaxed) {
        *last = read_arrow();
    }
    last.unwrap_or_default()
}

/// Notes that the pointer shapes are blanked (or back), so [`colours`] keeps the last.
pub(crate) fn set_hidden(hidden: bool) {
    // Under the lock, so a `colours` call can't read the arrow between this and the
    // shapes being blanked.
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if hidden && !HIDDEN.load(Ordering::Relaxed) {
        // Read once more first, so the arrow drawn while it's hidden has them.
        *last = read_arrow();
    }
    HIDDEN.store(hidden, Ordering::Relaxed);
}

/// The system arrow's colours (the user's scheme and size: Windows keeps the shared
/// arrow up to date), or `None` when its picture has no two plain colours.
fn read_arrow() -> Option<PointerColours> {
    // SAFETY: LoadCursorW with no module returns the shared system arrow, which must
    // not be destroyed. GetIconInfo makes two bitmaps the caller owns: both are deleted
    // below, whatever happens between.
    let info = unsafe {
        let arrow = LoadCursorW(None, IDC_ARROW).ok()?;
        let mut info = ICONINFO::default();
        GetIconInfo(HICON(arrow.0), &mut info).ok()?;
        info
    };
    let pixels = pixels_of(&info);
    for bm in [info.hbmColor, info.hbmMask] {
        if !bm.is_invalid() {
            // SAFETY: a bitmap GetIconInfo made for this call, deleted once.
            let _ = unsafe { DeleteObject(HGDIOBJ(bm.0)) };
        }
    }
    let (px, w) = pixels?;
    colours_of(&px, w)
}

/// The pointer's pixels and their width, from its colour bitmap (with alpha) or, for a
/// monochrome pointer, its mask's AND and XOR halves.
fn pixels_of(info: &ICONINFO) -> Option<(Vec<CursorPixel>, usize)> {
    let (w, mh, mask) = bgra_of(info.hbmMask)?;
    if info.hbmColor.is_invalid() {
        // Monochrome: the mask is twice as tall, AND above XOR; GetDIBits gives each
        // bit as black or white.
        let h = mh / 2;
        let plane = |y: usize, x: usize| mask[((y * w) + x) * 4] != 0;
        let px = (0..h)
            .flat_map(|y| (0..w).map(move |x| (y, x)))
            .map(|(y, x)| CursorPixel::from_masks(plane(y, x), plane(y + h, x)))
            .collect();
        return Some((px, w));
    }
    let (cw, ch, colour) = bgra_of(info.hbmColor)?;
    let has_alpha = colour.chunks_exact(4).any(|p| p[3] != 0);
    let px = colour
        .chunks_exact(4)
        .enumerate()
        .map(|(i, p)| {
            if has_alpha {
                CursorPixel::from_bgra([p[0], p[1], p[2], p[3]])
            } else if mask.get(i * 4).is_some_and(|&and| and == 0) && cw == w && ch <= mh {
                // An old colour pointer without alpha: the mask says where it's drawn.
                CursorPixel::Colour([p[2], p[1], p[0]])
            } else {
                CursorPixel::Clear
            }
        })
        .collect();
    Some((px, cw))
}

/// A bitmap's pixels as top-down 32-bit BGRA, with its width and height.
fn bgra_of(bm: HBITMAP) -> Option<(usize, usize, Vec<u8>)> {
    /// Larger than any pointer Windows draws (256 px at its largest size setting); a
    /// bitmap past it isn't read.
    const MAX_SIDE: i32 = 1024;
    if bm.is_invalid() {
        return None;
    }
    let mut info = BITMAP::default();
    // SAFETY: GetObjectW fills a BITMAP of the size given; `info` outlives the call.
    let got = unsafe {
        GetObjectW(
            HGDIOBJ(bm.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        )
    };
    let (w, h) = (info.bmWidth, info.bmHeight);
    if got == 0 || !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE * 2).contains(&h) {
        return None;
    }
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Negative: rows top-down.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let (w, h) = (w as usize, h as usize);
    let mut out = vec![0u8; w * h * 4];
    // SAFETY: the screen DC is released below; `out` holds exactly the 32-bit rows
    // `bmi` describes, and both outlive the call.
    let lines = unsafe {
        let dc = GetDC(None);
        let n = GetDIBits(
            dc,
            bm,
            0,
            h as u32,
            Some(out.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        n
    };
    (lines == h as i32).then_some((w, h, out))
}
