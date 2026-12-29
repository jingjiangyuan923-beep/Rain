//! UTF-8 text file I/O with BOM preservation, line-ending detection (LF/CRLF),
//! binary/null-byte rejection, and safe atomic-ish Windows replacement writes.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

/// Rio does not impose hard-coded size limits on user-opened text files or project searches;
/// file sizes are left under the user's explicit control.
pub const SEARCH_FILE_LIMIT: Option<u64> = None;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::Crlf => "\r\n",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::Crlf => "CRLF",
        }
    }

    pub fn detect(text: &str) -> Self {
        let mut crlf = 0usize;
        let mut lf = 0usize;
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() && (crlf + lf) < 64 {
            if bytes[i] == b'\n' {
                if i > 0 && bytes[i - 1] == b'\r' {
                    crlf += 1;
                } else {
                    lf += 1;
                }
            }
            i += 1;
        }
        if crlf > lf {
            Self::Crlf
        } else if lf > 0 {
            Self::Lf
        } else if cfg!(windows) {
            Self::Crlf
        } else {
            Self::Lf
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedText {
    /// Text normalized to LF internally for uniform rope/syntax handling.
    pub text: String,
    pub has_bom: bool,
    pub line_ending: LineEnding,
}

impl DecodedText {
    pub fn decode_bytes(raw: &[u8]) -> Result<Self, TextReadError> {
        if raw.contains(&0) {
            return Err(TextReadError::InvalidEncoding);
        }
        let (has_bom, slice) = if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
            (true, &raw[3..])
        } else {
            (false, raw)
        };
        let s = std::str::from_utf8(slice).map_err(|_| TextReadError::InvalidEncoding)?;
        let line_ending = LineEnding::detect(s);
        let text = if s.contains("\r\n") {
            s.replace("\r\n", "\n")
        } else {
            s.to_string()
        };
        Ok(Self {
            text,
            has_bom,
            line_ending,
        })
    }

    /// Encode back to disk bytes preserving original UTF-8 BOM and LF/CRLF endings.
    pub fn encode_bytes(text: &str, has_bom: bool, line_ending: LineEnding) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len() + 16);
        if has_bom {
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        match line_ending {
            LineEnding::Lf => out.extend_from_slice(text.as_bytes()),
            LineEnding::Crlf => {
                let mut first = true;
                for part in text.split('\n') {
                    if !first {
                        out.extend_from_slice(b"\r\n");
                    }
                    first = false;
                    let clean = part.strip_suffix('\r').unwrap_or(part);
                    out.extend_from_slice(clean.as_bytes());
                }
            }
        }
        out
    }
}

#[derive(Debug)]
pub enum TextReadError {
    NotRegularFile,
    TooLarge,
    InvalidEncoding,
    Io(io::Error),
}

impl std::fmt::Display for TextReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotRegularFile => write!(f, "目标不是普通文件"),
            Self::TooLarge => write!(f, "文件超过大小上限"),
            Self::InvalidEncoding => write!(f, "文件包含空字节或不是有效的 UTF-8 文本"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for TextReadError {}

pub fn read_utf8_file(path: &Path, limit: Option<u64>) -> Result<String, TextReadError> {
    let meta = fs::metadata(path).map_err(TextReadError::Io)?;
    if !meta.is_file() {
        return Err(TextReadError::NotRegularFile);
    }
    if let Some(max) = limit {
        if meta.len() > max {
            return Err(TextReadError::TooLarge);
        }
    }
    let raw = fs::read(path).map_err(TextReadError::Io)?;
    if let Some(max) = limit {
        if raw.len() as u64 > max {
            return Err(TextReadError::TooLarge);
        }
    }
    if raw.contains(&0) {
        return Err(TextReadError::InvalidEncoding);
    }
    String::from_utf8(raw).map_err(|_| TextReadError::InvalidEncoding)
}

pub fn read_decoded_text(path: &Path, limit: Option<u64>) -> Result<DecodedText, TextReadError> {
    let meta = fs::metadata(path).map_err(TextReadError::Io)?;
    if !meta.is_file() {
        return Err(TextReadError::NotRegularFile);
    }
    if let Some(max) = limit {
        if meta.len() > max {
            return Err(TextReadError::TooLarge);
        }
    }
    let raw = fs::read(path).map_err(TextReadError::Io)?;
    if let Some(max) = limit {
        if raw.len() as u64 > max {
            return Err(TextReadError::TooLarge);
        }
    }
    DecodedText::decode_bytes(&raw)
}

/// Write bytes safely: prefer writing to a sibling temporary file and atomically replacing,
/// with graceful fallback on Windows when antivirus/external handles transiently block rename.
pub fn write_bytes_safely(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent directory"))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("rio");
    let tmp = parent.join(format!(".{name}.rio-tmp-{}", uuid::Uuid::new_v4()));

    {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }

    // Retry atomic replacement briefly to ride out transient Windows Defender / Search Indexer locks.
    let mut last_err = None;
    for attempt in 0..3 {
        match replace_file(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && attempt < 2 => {
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            Err(e) => {
                last_err = Some(e);
                break;
            }
        }
    }

    let rename_err = last_err.unwrap_or_else(|| io::Error::other("replace failed"));
    let _ = fs::remove_file(&tmp);
    // If the target exists and is locked only against rename (e.g., hard-linked/indexed),
    // attempt direct truncation only if writable; otherwise surface the original error.
    if rename_err.kind() == io::ErrorKind::PermissionDenied {
        return Err(rename_err);
    }
    let mut f = File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}

#[cfg(windows)]
fn replace_file(tmp: &Path, target: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let src: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        MoveFileExW(
            PCWSTR(src.as_ptr()),
            PCWSTR(dst.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
        .map_err(|_| io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
fn replace_file(tmp: &Path, target: &Path) -> io::Result<()> {
    fs::rename(tmp, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_bom_and_crlf_roundtrip() {
        let raw = b"\xEF\xBB\xBFline1\r\nline2\r\n\xe4\xb8\xad\xe6\x96\x87";
        let decoded = DecodedText::decode_bytes(raw).unwrap();
        assert!(decoded.has_bom);
        assert_eq!(decoded.line_ending, LineEnding::Crlf);
        assert_eq!(decoded.text, "line1\nline2\n中文");

        let reencoded = DecodedText::encode_bytes(&decoded.text, decoded.has_bom, decoded.line_ending);
        assert_eq!(reencoded, raw);
    }

    #[test]
    fn rejects_null_bytes_and_invalid_utf8() {
        assert!(matches!(
            DecodedText::decode_bytes(b"abc\0def"),
            Err(TextReadError::InvalidEncoding)
        ));
        assert!(matches!(
            DecodedText::decode_bytes(&[0xff, 0xfe]),
            Err(TextReadError::InvalidEncoding)
        ));
    }
}
