//! Streaming SHA-256 + byte-size file fingerprinting.
//! Mirrors `Sources/AppCore/IO/FileFingerprint.swift`.

use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileFingerprint {
    pub size: u64,
    pub digest: [u8; 32],
}

impl FileFingerprint {
    pub fn of_bytes(data: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(data);
        let result = hasher.finalize();
        let mut digest = [0u8; 32];
        digest.copy_from_slice(&result);
        Self {
            size: data.len() as u64,
            digest,
        }
    }

    /// Stream files in 1 MiB chunks to avoid allocating another full copy in memory.
    pub fn of_path(path: &Path) -> Option<Self> {
        let mut file = File::open(path).ok()?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 1024 * 1024];
        let mut total: u64 = 0;
        loop {
            let n = file.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            total += n as u64;
            hasher.update(&buf[..n]);
        }
        let result = hasher.finalize();
        let mut digest = [0u8; 32];
        digest.copy_from_slice(&result);
        Some(Self {
            size: total,
            digest,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_distinguishes_content() {
        let a = FileFingerprint::of_bytes(b"hello rain");
        let b = FileFingerprint::of_bytes(b"hello rain");
        let c = FileFingerprint::of_bytes(b"hello wind");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.size, 10);
    }
}
