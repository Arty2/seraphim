//! Reads a release zip into memory, refusing anything odd.
//!
//! Only what a release zip needs: stored or deflated files, no encryption, no Zip64,
//! every size and CRC-32 checked, and only plain relative paths (no `..`, no drive, no
//! names Windows can't hold), so nothing lands outside the folder it's unpacked into.

/// A file from the zip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Its path inside the zip, parts joined by `/` ("assets/sounds/bell.wav").
    pub path: String,
    pub data: Vec<u8>,
}

/// Why a zip was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ZipError {
    /// Cut short (an unfinished download): its directory or a file's data is missing.
    #[error("zip truncated")]
    Truncated,
    /// Encrypted, Zip64 or packed in a way a release zip isn't.
    #[error("zip packed in an unsupported way")]
    Unsupported,
    /// A path that could land outside its folder, or one Windows can't hold.
    #[error("unsafe path in the zip")]
    BadPath,
    /// A size or CRC-32 that doesn't match its data.
    #[error("zip corrupt")]
    Corrupt,
    /// More than [`MAX_TOTAL`] unpacked.
    #[error("zip too large")]
    TooLarge,
}

/// The most a release unpacks to, all files together.
pub const MAX_TOTAL: usize = 512 << 20;

const END: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;

fn u16_at(b: &[u8], at: usize) -> Result<u16, ZipError> {
    b.get(at..at + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or(ZipError::Truncated)
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, ZipError> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or(ZipError::Truncated)
}

/// Every file in `zip` (folders are implied by the paths), checked.
pub fn read(zip: &[u8]) -> Result<Vec<File>, ZipError> {
    // The end record: 22 bytes, then a comment of up to 64 KB.
    let lowest = zip.len().saturating_sub(22 + 0xFFFF);
    let end = (lowest..=zip.len().saturating_sub(22))
        .rev()
        .find(|&at| u32_at(zip, at) == Ok(END))
        .ok_or(ZipError::Truncated)?;
    let count = u16_at(zip, end + 10)?;
    let size = u32_at(zip, end + 12)?;
    let start = u32_at(zip, end + 16)?;
    if count == 0xFFFF || size == u32::MAX || start == u32::MAX {
        return Err(ZipError::Unsupported);
    }
    let (start, size) = (start as usize, size as usize);
    if start.checked_add(size).is_none_or(|e| e > end) {
        return Err(ZipError::Truncated);
    }
    let mut files = Vec::new();
    let mut total = 0usize;
    let mut at = start;
    for _ in 0..count {
        if u32_at(zip, at)? != CENTRAL {
            return Err(ZipError::Corrupt);
        }
        let flags = u16_at(zip, at + 8)?;
        let method = u16_at(zip, at + 10)?;
        let crc = u32_at(zip, at + 16)?;
        let packed = u32_at(zip, at + 20)? as usize;
        let unpacked = u32_at(zip, at + 24)? as usize;
        let name_len = usize::from(u16_at(zip, at + 28)?);
        let extra_len = usize::from(u16_at(zip, at + 30)?);
        let comment_len = usize::from(u16_at(zip, at + 32)?);
        let local = u32_at(zip, at + 42)? as usize;
        let name = zip
            .get(at + 46..at + 46 + name_len)
            .ok_or(ZipError::Truncated)?;
        at += 46 + name_len + extra_len + comment_len;
        // Encrypted (bit 0) or patched (bit 5).
        if flags & 0b10_0001 != 0 {
            return Err(ZipError::Unsupported);
        }
        let name = std::str::from_utf8(name).map_err(|_why| ZipError::BadPath)?;
        let Some(path) = safe_path(name)? else {
            // A folder.
            continue;
        };
        total = total.saturating_add(unpacked);
        if total > MAX_TOTAL {
            return Err(ZipError::TooLarge);
        }
        if u32_at(zip, local)? != LOCAL {
            return Err(ZipError::Corrupt);
        }
        let from = local
            + 30
            + usize::from(u16_at(zip, local + 26)?)
            + usize::from(u16_at(zip, local + 28)?);
        let packed = zip.get(from..from + packed).ok_or(ZipError::Truncated)?;
        let data = match method {
            0 => packed.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(packed, unpacked)
                .map_err(|_why| ZipError::Corrupt)?,
            _ => return Err(ZipError::Unsupported),
        };
        if data.len() != unpacked || crc32fast::hash(&data) != crc {
            return Err(ZipError::Corrupt);
        }
        files.push(File { path, data });
    }
    Ok(files)
}

/// A zip entry's name as a safe relative path ("a/b.txt"); `None` for a folder.
fn safe_path(name: &str) -> Result<Option<String>, ZipError> {
    // Some Windows tools write `\` between parts.
    let name = name.replace('\\', "/");
    if name.ends_with('/') {
        return Ok(None);
    }
    let parts: Vec<&str> = name.split('/').collect();
    let ok = parts.iter().all(|p| {
        !p.is_empty()
            && *p != "."
            && *p != ".."
            && !p.ends_with(['.', ' '])
            && !p
                .chars()
                .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
            && !reserved(p)
    });
    if ok {
        Ok(Some(parts.join("/")))
    } else {
        Err(ZipError::BadPath)
    }
}

/// A name Windows keeps for a device (CON, NUL, COM1…), with any extension.
fn reserved(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
}

/// Builds zips for tests (and other modules' tests).
#[cfg(test)]
pub(crate) mod build {
    /// A zip of `files` (path, data), deflated when `deflate`.
    pub(crate) fn zip(files: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in files {
            let packed = if deflate {
                miniz_oxide::deflate::compress_to_vec(data, 6)
            } else {
                data.to_vec()
            };
            let method: u16 = if deflate { 8 } else { 0 };
            let crc = crc32fast::hash(data);
            let offset = out.len() as u32;
            let head = |sig: u32, central: bool| {
                let mut h = Vec::new();
                h.extend(sig.to_le_bytes());
                if central {
                    h.extend(20u16.to_le_bytes());
                }
                h.extend(20u16.to_le_bytes());
                h.extend(0x0800u16.to_le_bytes());
                h.extend(method.to_le_bytes());
                h.extend([0; 4]);
                h.extend(crc.to_le_bytes());
                h.extend((packed.len() as u32).to_le_bytes());
                h.extend((data.len() as u32).to_le_bytes());
                h.extend((name.len() as u16).to_le_bytes());
                h.extend(0u16.to_le_bytes());
                if central {
                    // Comment length, disk, attributes.
                    h.extend([0; 10]);
                    h.extend(offset.to_le_bytes());
                }
                h.extend(name.as_bytes());
                h
            };
            out.extend(head(super::LOCAL, false));
            out.extend(&packed);
            central.extend(head(super::CENTRAL, true));
        }
        let start = out.len() as u32;
        out.extend(&central);
        out.extend(super::END.to_le_bytes());
        out.extend([0; 4]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((central.len() as u32).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend([0; 2]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &[(&str, &[u8])] = &[
        ("seraphim.exe", b"MZ new build"),
        ("licenses/", b""),
        (
            "licenses/LICENSE.txt",
            b"GPL text GPL text GPL text GPL text",
        ),
        ("assets\\sounds\\bell.wav", b"RIFF...."),
    ];

    #[test]
    fn reads_stored_and_deflated_files() {
        for deflate in [false, true] {
            let files = read(&build::zip(FILES, deflate)).unwrap();
            let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
            assert_eq!(
                paths,
                [
                    "seraphim.exe",
                    "licenses/LICENSE.txt",
                    "assets/sounds/bell.wav"
                ]
            );
            assert_eq!(files[0].data, b"MZ new build");
            assert_eq!(files[1].data, b"GPL text GPL text GPL text GPL text");
        }
    }

    #[test]
    fn a_truncated_zip_is_refused() {
        let zip = build::zip(FILES, true);
        for keep in [0, 10, zip.len() / 2, zip.len() - 1] {
            assert_eq!(read(&zip[..keep]), Err(ZipError::Truncated), "{keep} bytes");
        }
        // The directory kept, a file's data cut out of the middle.
        let mut gap = zip.clone();
        gap.drain(40..45);
        let _ = read(&gap).unwrap_err();
    }

    #[test]
    fn a_changed_byte_is_refused() {
        let mut zip = build::zip(&[("a.txt", b"hello there")], false);
        let at = 30 + "a.txt".len() + 2;
        zip[at] ^= 1;
        assert_eq!(read(&zip), Err(ZipError::Corrupt));
    }

    #[test]
    fn paths_out_of_the_folder_are_refused() {
        for bad in [
            "../evil.exe",
            "a/../../evil.exe",
            "/abs.exe",
            "C:/Windows/evil.exe",
            "a//b",
            "a/./b",
            "file.txt:stream",
            "CON",
            "nul.txt",
            "COM1.log",
            "trailing.",
            "what?",
        ] {
            let zip = build::zip(&[(bad, b"x")], false);
            assert_eq!(read(&zip), Err(ZipError::BadPath), "{bad}");
        }
        let zip = build::zip(&[("console.txt", b"x"), ("COM10", b"y")], false);
        assert_eq!(read(&zip).map(|f| f.len()), Ok(2));
    }
}
