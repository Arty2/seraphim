//! The still pictures devices draw screens with: small copies of the media and the
//! patterns, never the files themselves.

use std::fmt::Write as _;
use std::sync::Arc;

use sha2::Digest as _;

/// How a picture is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    Png,
}

impl Format {
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
        }
    }
}

/// A small encoded picture. Its id comes from its bytes: it tells nothing of the file it
/// was made from, and a changed picture has another.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    id: String,
    pub format: Format,
    pub bytes: Arc<[u8]>,
}

impl Picture {
    pub fn new(format: Format, bytes: Vec<u8>) -> Self {
        let id = sha2::Sha256::digest(&bytes).iter().take(16).fold(
            String::with_capacity(32),
            |mut s, b| {
                let _ = write!(s, "{b:02x}");
                s
            },
        );
        Self {
            id,
            format,
            bytes: bytes.into(),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}, {} bytes)", self.id, self.bytes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_its_contents() {
        let a = Picture::new(Format::Png, b"one".to_vec());
        assert_eq!(a.id(), Picture::new(Format::Png, b"one".to_vec()).id());
        assert_ne!(a.id(), Picture::new(Format::Png, b"two".to_vec()).id());
        assert_eq!(a.id().len(), 32);
        assert!(a.id().bytes().all(|b| b.is_ascii_hexdigit()));
    }
}
