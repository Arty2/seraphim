//! The live picture of a screen, for devices.
//!
//! Its size, its colors as a video encoder wants them, and the encoder's H.264 written as
//! fragmented MP4, which a browser plays as it comes (Media Source Extensions).

use std::ops::Range;

use crate::model::IRect;
use crate::settings::ScreenResolution;
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use yuv::{
    BufferStoreMut, YuvBiPlanarImageMut, YuvConversionMode, YuvRange, YuvStandardMatrix,
    rgba_to_yuv_nv12,
};

/// Pictures a second.
pub const FPS: u32 = 30;
/// A picture that starts afresh comes this often, in pictures: a device that joins, or
/// one that fell behind, goes on from the last one.
pub const KEY_EVERY: u32 = 2 * FPS;
/// MP4's clock, ticks a second: divides evenly by [`FPS`].
const TICKS: u32 = 90_000;

impl ScreenResolution {
    /// The longer and the shorter side, pixels. No more than 1080p: Windows encodes the
    /// desktop on the processor, beside the show.
    pub const fn sides(self) -> (u32, u32) {
        match self {
            Self::P720 => (1280, 720),
            Self::P1080 => (1920, 1080),
        }
    }

    /// Bits a second: about as many a pixel.
    pub const fn bitrate(self) -> u32 {
        match self {
            Self::P720 => 4_000_000,
            Self::P1080 => 8_000_000,
        }
    }
}

/// The size a `w` × `h` screen is sent at: its shape, within `most`, never larger than
/// it is, both sides even as H.264 needs them.
pub fn fitted(w: u32, h: u32, most: ScreenResolution) -> (u32, u32) {
    let most = most.sides();
    let (long, short) = (f64::from(w.max(h).max(1)), f64::from(w.min(h).max(1)));
    let k = (f64::from(most.0) / long)
        .min(f64::from(most.1) / short)
        .min(1.0);
    let even = |side: u32| {
        let halves = (f64::from(side) * k / 2.0).round() as u32;
        halves.min(side / 2).max(1) * 2
    };
    (even(w), even(h))
}

/// Makes RGBA pictures into NV12 ones of another size, in BT.709's colors (limited range).
///
/// Kept from one picture to the next: it reuses its memory.
#[derive(Debug, Default)]
pub struct Nv12 {
    resizer: Resizer,
    /// The picture in its new size, still RGBA.
    small: Vec<u8>,
}

impl Nv12 {
    /// `rgba`, `from` in size, as NV12 of size `to` (both sides even, as [`fitted`] gives).
    ///
    /// `out` is made to fit. A picture with fewer bytes than its size says gives black.
    pub fn convert(&mut self, rgba: &[u8], from: (u32, u32), to: (u32, u32), out: &mut Vec<u8>) {
        let luma = to.0 as usize * to.1 as usize;
        out.resize(luma + luma / 2, 0);
        if self.try_convert(rgba, from, to, out).is_none() {
            let (y, uv) = out.split_at_mut(luma);
            y.fill(16);
            uv.fill(128);
        }
    }

    fn try_convert(
        &mut self,
        rgba: &[u8],
        (w, h): (u32, u32),
        (tw, th): (u32, u32),
        out: &mut [u8],
    ) -> Option<()> {
        let bytes = |w: u32, h: u32| w as usize * h as usize * 4;
        let rgba = rgba.get(..bytes(w, h)).filter(|b| !b.is_empty())?;
        let small = if (w, h) == (tw, th) {
            rgba
        } else {
            self.small.resize(bytes(tw, th), 0);
            let from = ImageRef::new(w, h, rgba, PixelType::U8x4).ok()?;
            let mut to = Image::from_slice_u8(tw, th, &mut self.small, PixelType::U8x4).ok()?;
            // Every source pixel counts, however much smaller it gets. The pictures are
            // opaque.
            let how = ResizeOptions::new()
                .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
                .use_alpha(false);
            self.resizer.resize(&from, &mut to, &how).ok()?;
            &self.small
        };
        let (y, uv) = out.split_at_mut(tw as usize * th as usize);
        let mut planes = YuvBiPlanarImageMut {
            y_plane: BufferStoreMut::Borrowed(y),
            y_stride: tw,
            uv_plane: BufferStoreMut::Borrowed(uv),
            uv_stride: tw,
            width: tw,
            height: th,
        };
        rgba_to_yuv_nv12(
            &mut planes,
            small,
            tw * 4,
            YuvRange::Limited,
            YuvStandardMatrix::Bt709,
            YuvConversionMode::Balanced,
        )
        .ok()
    }
}

/// One picture made of several displays'.
#[derive(Debug, Default)]
pub struct Whole {
    resizer: Resizer,
    /// One of them in its new size.
    part: Vec<u8>,
    /// RGBA, black where there's none of them.
    pub rgba: Vec<u8>,
}

impl Whole {
    /// Black, `size` large.
    pub fn clear(&mut self, size: (u32, u32)) {
        self.rgba.clear();
        let black = [0, 0, 0, u8::MAX];
        self.rgba
            .extend(black.repeat(size.0 as usize * size.1 as usize));
    }

    /// Puts `rgba`, `from` in size, at `at`, on this picture of size `size`; what's outside
    /// is left out. One with fewer bytes than its size says isn't put there.
    pub fn put(&mut self, size: (u32, u32), rgba: &[u8], from: (u32, u32), at: IRect) {
        let _ = self.try_put(size, rgba, from, at);
    }

    fn try_put(
        &mut self,
        size: (u32, u32),
        rgba: &[u8],
        (w, h): (u32, u32),
        at: IRect,
    ) -> Option<()> {
        let (tw, th) = (u32::try_from(at.w).ok()?, u32::try_from(at.h).ok()?);
        let bytes = |w: u32, h: u32| w as usize * h as usize * 4;
        let rgba = rgba.get(..bytes(w, h)).filter(|b| !b.is_empty())?;
        self.part.resize(bytes(tw, th), 0);
        let from = ImageRef::new(w, h, rgba, PixelType::U8x4).ok()?;
        let mut to = Image::from_slice_u8(tw, th, &mut self.part, PixelType::U8x4).ok()?;
        let how = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
            .use_alpha(false);
        self.resizer.resize(&from, &mut to, &how).ok()?;
        let all = IRect::new(0, 0, size.0.cast_signed(), size.1.cast_signed());
        let (left, right) = (at.x.max(0), at.right().min(all.w));
        if left >= right {
            return None;
        }
        // Nothing here is negative: both rectangles hold it.
        let index = |x: i32, y: i32, w: i32| (y as usize * w as usize + x as usize) * 4;
        let row = (right - left) as usize * 4;
        for y in at.y.max(0)..at.bottom().min(all.h) {
            let from = index(left - at.x, y - at.y, at.w);
            let to = index(left, y, all.w);
            let from = self.part.get(from..from + row)?;
            self.rgba.get_mut(to..to + row)?.copy_from_slice(from);
        }
        Some(())
    }
}

/// `r`, in a picture `from` large, in the same one `to` large: what touched still does.
pub fn scaled(r: IRect, from: (u32, u32), to: (u32, u32)) -> IRect {
    let at = |v: i32, from: u32, to: u32| {
        (f64::from(v) * f64::from(to) / f64::from(from.max(1))).round() as i32
    };
    let (x, y) = (at(r.x, from.0, to.0), at(r.y, from.1, to.1));
    let (right, bottom) = (at(r.right(), from.0, to.0), at(r.bottom(), from.1, to.1));
    IRect::new(x, y, right - x, bottom - y)
}

/// The parts (NAL units) of an encoder's output, without the start codes between them.
pub(super) fn units(stream: &[u8]) -> Vec<&[u8]> {
    let mut starts: Vec<Range<usize>> = Vec::new();
    let mut i = 0;
    while i + 3 <= stream.len() {
        if stream[i..].starts_with(&[0, 0, 1]) {
            starts.push(i..i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let ends = starts.iter().skip(1).map(|s| s.start).chain([stream.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(s, end)| {
            let unit = &stream[s.end..end];
            // A longer start code's first zero, and padding: a unit never ends in zeros.
            let zeros = unit.iter().rev().take_while(|b| **b == 0).count();
            &unit[..unit.len() - zeros]
        })
        .filter(|u| !u.is_empty())
        .collect()
}

/// What a browser needs before the first picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// What the video is, for `MediaSource.isTypeSupported`: `avc1.42c01f`.
    pub codec: String,
    pub bytes: Vec<u8>,
}

/// One picture, as a fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Set before the first, and when the encoder changes how it encodes.
    pub start: Option<Start>,
    /// It stands on its own.
    pub key: bool,
    pub bytes: Vec<u8>,
}

/// Writes an encoder's pictures as fragmented MP4.
#[derive(Debug)]
pub struct Writer {
    size: (u16, u16),
    /// The encoder's own description (sequence and picture parameters) last written.
    told: Option<(Vec<u8>, Vec<u8>)>,
    /// How many pictures were written.
    count: u32,
}

impl Writer {
    pub fn new((w, h): (u32, u32)) -> Self {
        let side = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
        Self {
            size: (side(w), side(h)),
            told: None,
            count: 0,
        }
    }

    /// The next picture, as the encoder gave it (Annex B). None until the first that
    /// stands on its own, with the encoder's description.
    ///
    /// Pictures follow one another without a gap in the film's time, whatever time the
    /// PC took: a gap would stop a browser.
    pub fn picture(&mut self, encoded: &[u8]) -> Option<Piece> {
        const SLICE: u8 = 1;
        const KEY_SLICE: u8 = 5;
        const SEQUENCE: u8 = 7;
        const PICTURE: u8 = 8;
        let (mut sequence, mut parameters) = (None, None);
        let mut sample = Vec::with_capacity(encoded.len() + 16);
        let mut key = false;
        for u in units(encoded) {
            match u[0] & 0x1F {
                // The last ones: the encoder's description of itself, put before its first
                // picture, may differ a little from the one in the picture, which holds.
                SEQUENCE => sequence = Some(u),
                PICTURE => parameters = Some(u),
                kind @ (SLICE | KEY_SLICE) => {
                    key |= kind == KEY_SLICE;
                    sample.extend((u.len() as u32).to_be_bytes());
                    sample.extend(u);
                }
                _ => {}
            }
        }
        if sample.is_empty() {
            return None;
        }
        let mut start = None;
        if let (Some(s), Some(p)) = (sequence, parameters)
            && key
            && s.len() >= 4
        {
            let now = (s.to_vec(), p.to_vec());
            if self.told.as_ref() != Some(&now) {
                start = Some(Start {
                    codec: format!("avc1.{:02x}{:02x}{:02x}", s[1], s[2], s[3]),
                    bytes: head(self.size, s, p),
                });
                self.told = Some(now);
            }
        }
        self.told.as_ref()?;
        self.count = self.count.wrapping_add(1);
        Some(Piece {
            start,
            key,
            bytes: fragment(self.count, key, &sample),
        })
    }
}

/// An MP4 box: its length, its name, what's in it.
fn boxed(name: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let length = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(length);
    out.extend((length as u32).to_be_bytes());
    out.extend(name);
    for p in parts {
        out.extend(*p);
    }
    out
}

fn numbers(list: &[u32]) -> Vec<u8> {
    list.iter().flat_map(|n| n.to_be_bytes()).collect()
}

/// The film's head: one video, whose pictures come in fragments.
fn head((w, h): (u16, u16), sequence: &[u8], parameters: &[u8]) -> Vec<u8> {
    const UNTURNED: [u32; 9] = [0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000];
    let unturned = numbers(&UNTURNED);
    let sides = [w.to_be_bytes(), h.to_be_bytes()].concat();
    let length = |b: &[u8]| (b.len() as u16).to_be_bytes();

    let avcc = boxed(
        b"avcC",
        &[
            // Version, profile, compatibility and level; lengths of four bytes; one
            // sequence.
            &[1, sequence[1], sequence[2], sequence[3], 0xFF, 0xE1],
            &length(sequence),
            sequence,
            &[1],
            &length(parameters),
            parameters,
        ],
    );
    // BT.709 throughout, limited range: as `nv12` makes it.
    let colr = boxed(b"colr", &[b"nclx", &[0, 1, 0, 1, 0, 1, 0]]);
    let avc1 = boxed(
        b"avc1",
        &[
            &[0, 0, 0, 0, 0, 0, 0, 1],
            &[0; 16],
            &sides,
            &numbers(&[0x0048_0000, 0x0048_0000, 0]),
            &[0, 1],
            &[0; 32],
            &[0, 24, 0xFF, 0xFF],
            &avcc,
            &colr,
        ],
    );
    let stsd = boxed(b"stsd", &[&numbers(&[0, 1]), &avc1]);
    // None here: every picture is in a fragment.
    let none = numbers(&[0, 0]);
    let stbl = boxed(
        b"stbl",
        &[
            &stsd,
            &boxed(b"stts", &[&none]),
            &boxed(b"stsc", &[&none]),
            &boxed(b"stsz", &[&numbers(&[0, 0, 0])]),
            &boxed(b"stco", &[&none]),
        ],
    );
    let here = boxed(b"url ", &[&numbers(&[1])]);
    let dinf = boxed(b"dinf", &[&boxed(b"dref", &[&numbers(&[0, 1]), &here])]);
    let vmhd = boxed(b"vmhd", &[&numbers(&[1, 0, 0])]);
    let minf = boxed(b"minf", &[&vmhd, &dinf, &stbl]);
    // The language: undetermined.
    let mdhd = boxed(
        b"mdhd",
        &[&numbers(&[0, 0, 0, TICKS, 0]), &[0x55, 0xC4, 0, 0]],
    );
    let hdlr = boxed(
        b"hdlr",
        &[&numbers(&[0, 0]), b"vide", &numbers(&[0, 0, 0]), &[0]],
    );
    let mdia = boxed(b"mdia", &[&mdhd, &hdlr, &minf]);
    let tkhd = boxed(
        b"tkhd",
        &[
            // Enabled, in the film; track 1.
            &numbers(&[3, 0, 0, 1, 0, 0, 0, 0, 0, 0]),
            &unturned,
            &numbers(&[u32::from(w) << 16, u32::from(h) << 16]),
        ],
    );
    let trak = boxed(b"trak", &[&tkhd, &mdia]);
    let mvhd = boxed(
        b"mvhd",
        &[
            // Normal speed, full volume.
            &numbers(&[0, 0, 0, TICKS, 0, 0x1_0000, 0x0100_0000, 0, 0]),
            &unturned,
            &numbers(&[0, 0, 0, 0, 0, 0, 2]),
        ],
    );
    let trex = boxed(b"trex", &[&numbers(&[0, 1, 1, 0, 0, 0])]);
    let mvex = boxed(b"mvex", &[&trex]);
    let ftyp = boxed(b"ftyp", &[b"iso5", &numbers(&[0x200]), b"iso5iso6mp41"]);
    [ftyp, boxed(b"moov", &[&mvhd, &trak, &mvex])].concat()
}

/// Picture `number`, from 1.
fn fragment(number: u32, key: bool, sample: &[u8]) -> Vec<u8> {
    let step = TICKS / FPS;
    let at = u64::from(number.wrapping_sub(1)) * u64::from(step);
    // Depends on none, or on others; and isn't a place to start from, unless it's a key.
    let flags = if key { 0x0200_0000 } else { 0x0101_0000 };
    let build = |data_at: u32| {
        let mfhd = boxed(b"mfhd", &[&numbers(&[0, number])]);
        // Counted from this fragment's start.
        let tfhd = boxed(b"tfhd", &[&numbers(&[0x02_0000, 1])]);
        let tfdt = boxed(b"tfdt", &[&numbers(&[0x0100_0000]), &at.to_be_bytes()]);
        // One picture: where it is, how long it shows, its length, its flags.
        let trun = [0x0000_0701, 1, data_at, step, sample.len() as u32, flags];
        let trun = boxed(b"trun", &[&numbers(&trun)]);
        boxed(b"moof", &[&mfhd, &boxed(b"traf", &[&tfhd, &tfdt, &trun])])
    };
    let moof = build(build(0).len() as u32 + 8);
    [moof, boxed(b"mdat", &[sample])].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_displays_make_one_picture() {
        let of = |c: u8, n: usize| [c, c, c, 255].repeat(n);
        let mut whole = Whole::default();
        whole.clear((4, 2));
        // The second starts half way, goes out at the right, and the first lies over it.
        whole.put((4, 2), &of(20, 8), (4, 2), IRect::new(1, 0, 4, 2));
        whole.put((4, 2), &of(10, 4), (2, 2), IRect::new(0, 0, 2, 1));
        let grey: Vec<u8> = whole.rgba.chunks(4).map(|p| p[0]).collect();
        assert_eq!(grey, [10, 10, 20, 20, 0, 20, 20, 20]);
        // One with too few bytes, or wholly outside, changes nothing.
        let before = whole.rgba.clone();
        whole.put((4, 2), &[1, 2], (2, 2), IRect::new(0, 0, 2, 2));
        whole.put((4, 2), &of(9, 4), (2, 2), IRect::new(4, 0, 2, 2));
        whole.put((4, 2), &of(9, 4), (2, 2), IRect::new(-2, 0, 2, 2));
        assert_eq!(whole.rgba, before);
        // Halves still touch at an odd size.
        let halves = [
            IRect::new(0, 0, 1920, 1080),
            IRect::new(1920, 0, 1920, 1080),
        ];
        let [a, b] = halves.map(|r| scaled(r, (3840, 1080), (1278, 360)));
        assert_eq!((a.right(), b.right()), (b.x, 1278));
    }

    #[test]
    fn a_screen_is_sent_in_its_shape_and_never_larger() {
        use ScreenResolution::{P720, P1080};
        for (screen, sent) in [
            ((1920, 1080), (1280, 720)),
            ((3840, 2160), (1280, 720)),
            ((1080, 1920), (720, 1280)),
            ((1920, 1200), (1152, 720)),
            ((1024, 768), (960, 720)),
            ((3440, 1440), (1280, 536)),
            ((800, 601), (800, 600)),
        ] {
            assert_eq!(fitted(screen.0, screen.1, P720), sent, "{screen:?}");
        }
        for (screen, sent) in [
            ((3840, 2160), (1920, 1080)),
            ((1200, 1920), (1080, 1728)),
            ((1280, 720), (1280, 720)),
        ] {
            assert_eq!(fitted(screen.0, screen.1, P1080), sent, "{screen:?}");
        }
        assert_eq!(fitted(0, 0, P720), (2, 2));
    }

    #[test]
    fn colors_are_bt709s() {
        let mut out = Vec::new();
        for (rgb, yuv) in [
            ([0, 0, 0], [16, 128, 128]),
            ([255, 255, 255], [235, 128, 128]),
            ([255, 0, 0], [63, 102, 240]),
            ([0, 255, 0], [173, 42, 26]),
            ([0, 0, 255], [32, 240, 118]),
        ] {
            let px = [rgb[0], rgb[1], rgb[2], 255].repeat(6 * 4);
            Nv12::default().convert(&px, (6, 4), (4, 2), &mut out);
            assert_eq!(out.len(), 4 * 2 * 3 / 2);
            let got = [out[0], out[8], out[9]];
            for (g, y) in got.iter().zip(yuv) {
                assert!(g.abs_diff(y) <= 1, "{rgb:?}: {got:?}, not {yuv:?}");
            }
            assert!(out[..8].iter().all(|y| *y == out[0]));
        }
    }

    #[test]
    fn a_smaller_picture_keeps_its_places() {
        // Left half black, right half white, and too few bytes.
        let row: Vec<u8> = (0..16)
            .flat_map(|x| [if x < 8 { 0 } else { 255 }; 4])
            .collect();
        let mut out = Vec::new();
        let mut nv12 = Nv12::default();
        nv12.convert(&row.repeat(8), (16, 8), (8, 4), &mut out);
        // Black and white meet in the middle, where a pixel each side may take of the other.
        for line in out[..32].chunks_exact(8) {
            assert_eq!((&line[..3], &line[5..]), (&[16; 3][..], &[235; 3][..]));
            assert!(line[3] < 60 && line[4] > 190, "{line:?}");
        }
        // The same size: its pixels as they are.
        nv12.convert(&row.repeat(8), (16, 8), (16, 8), &mut out);
        assert_eq!(out[..16], [[16; 8], [235; 8]].concat());
        nv12.convert(&row, (16, 8), (8, 4), &mut out);
        assert!(out[..32].iter().all(|y| *y == 16) && out[32..].iter().all(|c| *c == 128));
    }

    const SEQUENCE: &[u8] = &[0x67, 0x42, 0xC0, 0x1F, 1, 2];
    const PARAMETERS: &[u8] = &[0x68, 3, 4];

    fn key(slice: &[u8]) -> Vec<u8> {
        let long: &[u8] = &[0, 0, 0, 1];
        [long, SEQUENCE, long, PARAMETERS, &[0, 0, 1], slice].concat()
    }

    #[test]
    fn units_come_without_what_parts_them() {
        assert_eq!(
            units(&key(&[0x65, 9, 0, 0, 3, 1])),
            [SEQUENCE, PARAMETERS, &[0x65, 9, 0, 0, 3, 1]]
        );
        assert!(units(&[]).is_empty());
        assert!(units(&[0, 0, 1]).is_empty());
        assert!(units(&[5, 6, 7]).is_empty());
    }

    #[test]
    fn nothing_before_a_picture_that_stands_alone() {
        let mut w = Writer::new((1280, 720));
        assert_eq!(w.picture(&[0, 0, 1, 0x41, 5]), None);
        assert_eq!(w.picture(&[0, 0, 1, 0x65, 5]), None);
        let first = w.picture(&key(&[0x65, 7, 8])).unwrap();
        assert!(first.key);
        assert_eq!(first.start.unwrap().codec, "avc1.42c01f");
        // Four bytes of length, then the slice, at the very end.
        assert!(first.bytes.ends_with(&[0, 0, 0, 3, 0x65, 7, 8]));
        let next = w.picture(&[0, 0, 0, 1, 0x41, 5]).unwrap();
        assert!(!next.key && next.start.is_none());
        // The same description again isn't told again.
        assert!(w.picture(&key(&[0x65, 7])).unwrap().start.is_none());
    }

    #[test]
    fn the_description_in_the_picture_goes_before_the_encoders_own() {
        let mut w = Writer::new((1280, 720));
        // The encoder's own first, a byte off, then the picture's, as every later one has.
        let mut first = vec![0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1F, 0x99];
        first.extend(key(&[0x65, 7]));
        assert!(w.picture(&first).unwrap().start.is_some());
        assert!(w.picture(&key(&[0x65, 7])).unwrap().start.is_none());
    }

    /// The boxes in `b` from `at`, by name with where their insides are.
    fn walk(b: &[u8]) -> Vec<(String, Range<usize>)> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < b.len() {
            let n = u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as usize;
            assert!(n >= 8 && at + n <= b.len());
            out.push((
                String::from_utf8_lossy(&b[at + 4..at + 8]).into(),
                at + 8..at + n,
            ));
            at += n;
        }
        out
    }

    #[test]
    fn a_fragment_says_where_its_picture_is_and_when() {
        let mut w = Writer::new((1280, 720));
        w.picture(&key(&[0x65, 7, 8])).unwrap();
        let b = w.picture(&[0, 0, 1, 0x41, 5]).unwrap().bytes;
        let top = walk(&b);
        assert_eq!((top[0].0.as_str(), top[1].0.as_str()), ("moof", "mdat"));
        let moof = &b[top[0].1.clone()];
        let traf = walk(moof)[1].1.clone();
        let traf = &moof[traf];
        let inside = walk(traf);
        let number = |i: usize, at: usize| {
            let s = &traf[inside[i].1.clone()];
            u32::from_be_bytes(s[at..at + 4].try_into().unwrap())
        };
        // One picture later than the first.
        assert_eq!(number(1, 8), 3000);
        assert_eq!(number(2, 8) as usize, top[1].1.start);
        assert_eq!(number(2, 16), 4 + 2);
    }
}
