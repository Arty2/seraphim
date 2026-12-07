//! What a file is, by its first bytes rather than its name: a picture renamed `.mp4`, or
//! a web page saved as `.svg`, is told apart before it's opened. Pure: tested here.

/// How many bytes from a file's start [`sniff`] looks at.
pub const HEAD_LEN: usize = 4096;

/// A file format told by its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Gif,
    Bmp,
    /// TIFF, and the camera raw files built on it (DNG, CR2, NEF, ARW, ORF, RW2).
    Tiff,
    RawFuji,
    Ico,
    WebP,
    /// HEIC / HEIF / AVIF and Canon's CR3: ISO media files holding a picture.
    IsoPicture,
    JpegXl,
    Svg,
    /// MP4, M4V, MOV: ISO media files holding a video.
    IsoVideo,
    Matroska,
    Avi,
    Asf,
    Mpeg,
    MpegTs,
    Ogg,
    Wav,
    Mp3,
    Flac,
}

/// What a format holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Picture,
    /// An SVG drawing (a picture too, drawn from its shapes).
    Drawing,
    Video,
    Sound,
}

impl Format {
    /// What it holds.
    pub fn kind(self) -> Kind {
        use Format::*;
        match self {
            Png | Jpeg | Gif | Bmp | Tiff | RawFuji | Ico | WebP | IsoPicture | JpegXl => {
                Kind::Picture
            }
            Svg => Kind::Drawing,
            IsoVideo | Matroska | Avi | Asf | Mpeg | MpegTs | Ogg => Kind::Video,
            Wav | Mp3 | Flac => Kind::Sound,
        }
    }

    /// Its common name, for messages.
    pub fn name(self) -> &'static str {
        use Format::*;
        match self {
            Png => "PNG",
            Jpeg => "JPEG",
            Gif => "GIF",
            Bmp => "BMP",
            Tiff => "TIFF",
            RawFuji => "RAF",
            Ico => "ICO",
            WebP => "WebP",
            IsoPicture => "HEIF",
            JpegXl => "JPEG XL",
            Svg => "SVG",
            IsoVideo => "MP4",
            Matroska => "MKV",
            Avi => "AVI",
            Asf => "WMV",
            Mpeg => "MPEG",
            MpegTs => "MPEG-TS",
            Ogg => "Ogg",
            Wav => "WAV",
            Mp3 => "MP3",
            Flac => "FLAC",
        }
    }
}

/// ISO media brands of files holding a picture (the rest hold video).
const PICTURE_BRANDS: [&[u8; 4]; 11] = [
    b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1", b"avif", b"avis",
    b"crx ",
];

/// The format of a file starting with `head` (its first [`HEAD_LEN`] bytes or fewer);
/// `None` when it's none Seraphim knows.
pub fn sniff(head: &[u8]) -> Option<Format> {
    use Format::*;
    let at = |i: usize, sig: &[u8]| head.get(i..i + sig.len()) == Some(sig);
    Some(if at(0, b"\x89PNG\r\n\x1a\n") {
        Png
    } else if at(0, b"\xff\xd8\xff") {
        Jpeg
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        Gif
    } else if at(0, b"BM") && head.len() >= 14 {
        Bmp
    } else if at(0, b"II*\0")
        || at(0, b"MM\0*")
        || at(0, b"IIRO")
        || at(0, b"IIRS")
        || at(0, b"IIU\0")
    {
        Tiff
    } else if at(0, b"FUJIFILMCCD-RAW") {
        RawFuji
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        WebP
    } else if at(0, b"RIFF") && at(8, b"AVI ") {
        Avi
    } else if at(0, b"RIFF") && at(8, b"WAVE") {
        Wav
    } else if at(0, b"\xff\x0a") || at(0, b"\0\0\0\x0cJXL \r\n\x87\n") {
        JpegXl
    } else if at(4, b"ftyp") {
        let brand = head.get(8..12).unwrap_or_default();
        if PICTURE_BRANDS.iter().any(|b| brand == *b) {
            IsoPicture
        } else {
            IsoVideo
        }
    } else if at(4, b"moov") || at(4, b"mdat") || at(4, b"wide") || at(4, b"free") {
        IsoVideo
    } else if at(0, b"\0\0\x01\0") && head.get(4..6).is_some_and(|n| n != [0, 0]) {
        // An icon: reserved 0, type 1, and at least one image (after the ISO boxes, as
        // a 256-byte first box starts the same way).
        Ico
    } else if at(0, b"\x1a\x45\xdf\xa3") {
        Matroska
    } else if at(0, b"\x30\x26\xb2\x75\x8e\x66\xcf\x11") {
        Asf
    } else if at(0, b"\0\0\x01\xba") || at(0, b"\0\0\x01\xb3") {
        Mpeg
    } else if (at(0, b"\x47") && at(188, b"\x47")) || (at(4, b"\x47") && at(196, b"\x47")) {
        MpegTs
    } else if at(0, b"OggS") {
        Ogg
    } else if at(0, b"fLaC") {
        Flac
    } else if at(0, b"ID3")
        || (head.len() >= 2 && head[0] == 0xff && head[1] & 0xe0 == 0xe0 && head[1] != 0xfe)
    {
        Mp3
    } else if is_svg(head) {
        Svg
    } else {
        return None;
    })
}

/// Whether `head` is the start of an SVG: XML text (after a byte-order mark, white space,
/// an XML declaration, comments or a doctype) whose first element is `<svg`.
fn is_svg(head: &[u8]) -> bool {
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    // Notepad's "Unicode": UTF-16 with its byte-order mark.
    let utf16 = |be: bool, b: &[u8]| -> String {
        let units: Vec<u16> = b
            .chunks_exact(2)
            .map(|c| {
                if be {
                    u16::from_be_bytes([c[0], c[1]])
                } else {
                    u16::from_le_bytes([c[0], c[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    let text = match head {
        [0xff, 0xfe, rest @ ..] => utf16(false, rest).into(),
        [0xfe, 0xff, rest @ ..] => utf16(true, rest).into(),
        _ => String::from_utf8_lossy(head),
    };
    let mut rest = text.trim_start();
    loop {
        if rest.starts_with("<svg") {
            return true;
        }
        let skip = if rest.starts_with("<?") {
            rest.find("?>").map(|i| i + 2)
        } else if rest.starts_with("<!--") {
            rest.find("-->").map(|i| i + 3)
        } else if rest.starts_with("<!") {
            // A doctype may hold declarations in brackets (Illustrator's entities): past
            // its closing bracket first.
            let end = match (rest.find('['), rest.find('>')) {
                (Some(b), Some(g)) if b < g => rest[b..].find(']').map(|c| b + c),
                _ => Some(0),
            };
            end.and_then(|e| rest[e..].find('>').map(|i| e + i + 1))
        } else {
            None
        };
        match skip {
            Some(i) => rest = rest[i..].trim_start(),
            None => return false,
        }
    }
}

/// Why a file isn't what its name says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Mismatch {
    /// Its contents are no format Seraphim knows.
    #[error("its contents are no known format")]
    Unknown,
    /// It's this format, which isn't the kind wanted.
    #[error("it's a {} file inside", .0.name())]
    Other(Format),
}

/// Whether a file starting with `head` is the kind wanted (a picture: an SVG drawing
/// counts as one).
///
/// # Errors
///
/// What it is instead.
pub fn check(head: &[u8], want: Kind) -> Result<Format, Mismatch> {
    let f = sniff(head).ok_or(Mismatch::Unknown)?;
    let ok = f.kind() == want || (want == Kind::Picture && f.kind() == Kind::Drawing);
    if ok { Ok(f) } else { Err(Mismatch::Other(f)) }
}

/// The first [`HEAD_LEN`] bytes of the file at `path`.
///
/// # Errors
///
/// When it can't be read.
pub fn read_head(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut head = Vec::with_capacity(HEAD_LEN);
    std::fs::File::open(path)?
        .take(HEAD_LEN as u64)
        .read_to_end(&mut head)?;
    Ok(head)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iso(brand: &[u8; 4]) -> Vec<u8> {
        let mut v = b"\0\0\0\x18ftyp".to_vec();
        v.extend_from_slice(brand);
        v.extend_from_slice(&[0; 8]);
        v
    }

    #[test]
    fn formats_by_their_first_bytes() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n\0\0"), Some(Format::Png));
        assert_eq!(sniff(b"\xff\xd8\xff\xe0JFIF"), Some(Format::Jpeg));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some(Format::WebP));
        assert_eq!(sniff(b"RIFF\0\0\0\0AVI LIST"), Some(Format::Avi));
        assert_eq!(sniff(&iso(b"heic")), Some(Format::IsoPicture));
        assert_eq!(sniff(&iso(b"avif")), Some(Format::IsoPicture));
        assert_eq!(sniff(&iso(b"isom")), Some(Format::IsoVideo));
        assert_eq!(sniff(&iso(b"qt  ")), Some(Format::IsoVideo));
        assert_eq!(sniff(b"\x1a\x45\xdf\xa3\x01"), Some(Format::Matroska));
        assert_eq!(sniff(b"ID3\x04\0"), Some(Format::Mp3));
        let mut ts = vec![0u8; 400];
        ts[0] = 0x47;
        ts[188] = 0x47;
        assert_eq!(sniff(&ts), Some(Format::MpegTs));
        assert_eq!(sniff(b"\0\0\x01\0\x01\0\x20\x20"), Some(Format::Ico));
        // A first ISO box of 256 bytes isn't an icon; a UTF-16 text isn't an MP3.
        let mut mp4 = b"\0\0\x01\0ftypisom".to_vec();
        mp4.extend_from_slice(&[0; 8]);
        assert_eq!(sniff(&mp4), Some(Format::IsoVideo));
        assert_ne!(sniff(b"\xff\xfe<\0s\0v\0g\0"), Some(Format::Mp3));
        assert_eq!(sniff(b""), None);
        assert_eq!(sniff(b"<html><body>"), None);
    }

    #[test]
    fn an_svg_is_xml_whose_first_element_is_svg() {
        for ok in [
            "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            "\u{feff}<?xml version=\"1.0\"?>\n<!-- made by hand -->\n<!DOCTYPE svg>\n  <svg>",
            "<?xml version=\"1.0\"?><!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"x.dtd\" [<!ENTITY ns_flows \"http://ns.adobe.com/Flows/1.0/\">]><svg>",
        ] {
            assert_eq!(sniff(ok.as_bytes()), Some(Format::Svg), "{ok}");
        }
        let wide: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain("<svg>".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(sniff(&wide), Some(Format::Svg), "UTF-16");
        for bad in [
            "<html><svg>",
            "<?xml version=\"1.0\"?><x/>",
            "svg",
            "<!-- never closed",
        ] {
            assert_ne!(sniff(bad.as_bytes()), Some(Format::Svg), "{bad}");
        }
    }

    #[test]
    fn files_are_checked_against_what_they_should_be() {
        assert_eq!(check(b"\x89PNG\r\n\x1a\n", Kind::Picture), Ok(Format::Png));
        assert_eq!(check(b"<svg>", Kind::Picture), Ok(Format::Svg));
        assert_eq!(check(b"<svg>", Kind::Drawing), Ok(Format::Svg));
        assert_eq!(
            check(b"\x89PNG\r\n\x1a\n", Kind::Drawing),
            Err(Mismatch::Other(Format::Png))
        );
        assert_eq!(
            check(&iso(b"isom"), Kind::Picture),
            Err(Mismatch::Other(Format::IsoVideo))
        );
        assert_eq!(check(b"hello", Kind::Video), Err(Mismatch::Unknown));
        // The shipped patterns pass.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/patterns");
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let head = read_head(&e.path()).unwrap();
            assert_eq!(
                check(&head, Kind::Drawing),
                Ok(Format::Svg),
                "{:?}",
                e.path()
            );
        }
    }
}
