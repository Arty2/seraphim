//! How long the picture track of an MP4 or MOV file is.
//!
//! The file's own length is its longest track's, often the sound's. Only box headers and a
//! few fixed fields are read, wherever they are in the file; nothing is trusted. Pure:
//! tested here.

use std::io::{Read, Seek, SeekFrom};

/// More boxes than this at one level isn't a file anyone made to be played.
const BOXES_MOST: usize = 4096;
/// Tracks looked at for the picture's: each takes some reading.
const TRACKS_MOST: usize = 64;
/// The longest video believed, seconds (a week).
const SECS_MOST: f64 = 7.0 * 24.0 * 3600.0;

type Name = [u8; 4];

/// A box's contents: where they start and end in the file.
#[derive(Debug, Clone, Copy)]
struct Inside {
    start: u64,
    end: u64,
}

fn bytes<const N: usize>(r: &mut impl Read) -> Option<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b).ok()?;
    Some(b)
}

/// The boxes named `name` inside `within`.
fn find(r: &mut (impl Read + Seek), within: Inside, name: Name) -> Option<Vec<Inside>> {
    let mut found = Vec::new();
    let mut at = within.start;
    for _ in 0..BOXES_MOST {
        if within.end.saturating_sub(at) < 8 {
            break;
        }
        r.seek(SeekFrom::Start(at)).ok()?;
        let size = u64::from(u32::from_be_bytes(bytes(r)?));
        let kind: Name = bytes(r)?;
        let (head, size) = match size {
            // To the end.
            0 => (8, within.end - at),
            1 => (16, u64::from_be_bytes(bytes(r)?)),
            s => (8, s),
        };
        let end = at.checked_add(size).filter(|e| *e <= within.end)?;
        if size < head {
            return None;
        }
        if kind == name {
            found.push(Inside {
                start: at + head,
                end,
            });
        }
        at = end;
    }
    Some(found)
}

fn first(r: &mut (impl Read + Seek), within: Inside, name: Name) -> Option<Inside> {
    find(r, within, name)?.first().copied()
}

/// The duration at the end of a `tkhd` (after `skip` bytes that follow its two dates) or
/// an `mdhd` or `mvhd`, whose time scale is there: (time scale if asked for, duration).
fn duration(r: &mut (impl Read + Seek), b: Inside, skip: usize) -> Option<(u32, u64)> {
    r.seek(SeekFrom::Start(b.start)).ok()?;
    let [version, ..] = bytes::<4>(r)?;
    let wide = version == 1;
    let dates = if wide { 16 } else { 8 };
    r.seek(SeekFrom::Current(dates)).ok()?;
    // The time scale, or a track's number and a gap.
    let scale = u32::from_be_bytes(bytes(r)?);
    r.seek(SeekFrom::Current(skip as i64)).ok()?;
    let long = if wide {
        Some(u64::from_be_bytes(bytes(r)?)).filter(|d| *d != u64::MAX)
    } else {
        Some(u32::from_be_bytes(bytes(r)?))
            .filter(|d| *d != u32::MAX)
            .map(u64::from)
    }?;
    Some((scale, long))
}

/// The picture track's length, seconds; `None` for a file that isn't MP4 or MOV, or that
/// doesn't say.
pub fn picture_secs(r: &mut (impl Read + Seek)) -> Option<f64> {
    let end = r.seek(SeekFrom::End(0)).ok()?;
    let movie = first(r, Inside { start: 0, end }, *b"moov")?;
    let secs = |(scale, long): (u32, u64)| {
        (scale > 0 && long > 0)
            .then(|| long as f64 / f64::from(scale))
            .filter(|s| *s < SECS_MOST)
    };
    for track in find(r, movie, *b"trak")?.into_iter().take(TRACKS_MOST) {
        let media = first(r, track, *b"mdia")?;
        let handler = first(r, media, *b"hdlr")?;
        r.seek(SeekFrom::Start(handler.start + 8)).ok()?;
        if bytes::<4>(r)? != *b"vide" {
            continue;
        }
        // As it's played, cuts at its ends left out: in the movie's own time scale.
        let head = first(r, movie, *b"mvhd").and_then(|b| duration(r, b, 0));
        let cut = first(r, track, *b"tkhd").and_then(|b| duration(r, b, 4));
        if let (Some((scale, _)), Some((_, long))) = (head, cut)
            && let Some(s) = secs((scale, long))
        {
            return Some(s);
        }
        let own = first(r, media, *b"mdhd")?;
        return duration(r, own, 0).and_then(secs);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn boxed(name: &[u8; 4], inside: &[u8]) -> Vec<u8> {
        let mut b = (inside.len() as u32 + 8).to_be_bytes().to_vec();
        b.extend(name);
        b.extend(inside);
        b
    }

    /// An `mvhd` or `mdhd` (`gap` 0) or `tkhd` (4), version 0.
    fn head(name: &[u8; 4], scale: u32, gap: usize, long: u32) -> Vec<u8> {
        let mut b = vec![0; 12];
        b.extend(scale.to_be_bytes());
        b.extend(vec![0; gap]);
        b.extend(long.to_be_bytes());
        boxed(name, &b)
    }

    fn track(kind: &[u8; 4], shown_ms: u32, own_ms: u32) -> Vec<u8> {
        let mut handler = vec![0; 8];
        handler.extend(kind);
        let media = [head(b"mdhd", 1000, 0, own_ms), boxed(b"hdlr", &handler)].concat();
        boxed(
            b"trak",
            &[head(b"tkhd", 1, 4, shown_ms), boxed(b"mdia", &media)].concat(),
        )
    }

    fn file(tracks: &[Vec<u8>]) -> Vec<u8> {
        let movie = [head(b"mvhd", 1000, 0, 99_000), tracks.concat()].concat();
        [
            boxed(b"ftyp", b"isom"),
            boxed(b"mdat", &[7; 50]),
            boxed(b"moov", &movie),
        ]
        .concat()
    }

    #[test]
    fn the_pictures_length_not_the_sounds() {
        let read = |f: Vec<u8>| picture_secs(&mut Cursor::new(f));
        let sound = track(b"soun", 60_500, 60_500);
        assert_eq!(
            read(file(&[sound.clone(), track(b"vide", 60_000, 60_100)])),
            Some(60.0)
        );
        // No length as it's played: the track's own.
        assert_eq!(read(file(&[track(b"vide", 0, 60_100)])), Some(60.1));
        assert_eq!(read(file(&[sound])), None);
        assert_eq!(read(file(&[track(b"vide", 0, 0)])), None);
    }

    #[test]
    fn a_broken_file_says_nothing() {
        let whole = file(&[track(b"vide", 60_000, 60_000)]);
        for cut in 0..whole.len() {
            assert_eq!(picture_secs(&mut Cursor::new(&whole[..cut])), None);
        }
        // Any byte wrong: an answer or none, but it ends.
        for i in 0..whole.len() {
            for wrong in [0, 1, 0xff] {
                let mut f = whole.clone();
                f[i] = wrong;
                let _ = picture_secs(&mut Cursor::new(f));
            }
        }
    }
}
