//! Memory-mapped read-only viewer for huge logs (> 10 MB, e.g. 100 MB / 1M lines).
//! Indexes only the initial viewport synchronously for instant first paint, then
//! builds a sparse line offset table (1 entry per 128 lines) in the background so
//! memory stays tiny (< 1 MB of index for 1M lines).

use memmap2::Mmap;
use std::fs::File;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const SPARSE_STRIDE: usize = 128;
const INITIAL_SCAN_LINES: usize = 512;

#[derive(Debug, Clone)]
pub struct SparseLineIndex {
    /// Byte offset of every `SPARSE_STRIDE`-th line (line 0, 128, 256, ...).
    checkpoints: Vec<usize>,
    pub total_lines: usize,
    pub indexed_bytes: usize,
    pub complete: bool,
}

impl SparseLineIndex {
    /// Fast initial scan for immediate first-screen rendering (< 1 ms).
    pub fn scan_initial(bytes: &[u8]) -> Self {
        let mut checkpoints = vec![0usize];
        let mut lines = 1usize;
        let mut pos = 0usize;
        while pos < bytes.len() && lines < INITIAL_SCAN_LINES {
            if bytes[pos] == b'\n' {
                let next = pos + 1;
                if lines.is_multiple_of(SPARSE_STRIDE) {
                    checkpoints.push(next);
                }
                lines += 1;
            }
            pos += 1;
        }
        Self {
            checkpoints,
            total_lines: lines,
            indexed_bytes: pos,
            complete: pos >= bytes.len(),
        }
    }

    /// Complete full-file sparse line indexing (call on a background thread).
    pub fn scan_full(bytes: &[u8], cancelled: &AtomicBool) -> Option<Self> {
        let mut checkpoints = vec![0usize];
        let mut lines = 1usize;
        for (i, &b) in bytes.iter().enumerate() {
            if i & 0xFFFF == 0 && cancelled.load(Ordering::Relaxed) {
                return None;
            }
            if b == b'\n' {
                if lines.is_multiple_of(SPARSE_STRIDE) {
                    checkpoints.push(i + 1);
                }
                lines += 1;
            }
        }
        Some(Self {
            checkpoints,
            total_lines: lines,
            indexed_bytes: bytes.len(),
            complete: true,
        })
    }

    /// Locate the exact byte range of `line_idx` (0-based), scanning at most `SPARSE_STRIDE` lines.
    pub fn line_byte_range(&self, bytes: &[u8], line_idx: usize) -> Option<Range<usize>> {
        let block = line_idx / SPARSE_STRIDE;
        let start_hint = *self.checkpoints.get(block)?;
        let mut cur_line = block * SPARSE_STRIDE;
        let mut pos = start_hint;

        while cur_line < line_idx {
            let rel = bytes.get(pos..)?.iter().position(|&b| b == b'\n')?;
            pos += rel + 1;
            cur_line += 1;
        }
        if pos > bytes.len() {
            return None;
        }
        let end = match bytes[pos..].iter().position(|&b| b == b'\n') {
            Some(rel) => pos + rel,
            None => bytes.len(),
        };
        let trimmed_end = if end > pos && bytes[end - 1] == b'\r' {
            end - 1
        } else {
            end
        };
        Some(pos..trimmed_end)
    }
}

pub struct LargeFileView {
    pub path: PathBuf,
    mmap: Arc<Mmap>,
    pub index: SparseLineIndex,
}

impl LargeFileView {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        // Safety: opened read-only; caller treats the viewer as read-only snapshot.
        let mmap = unsafe { Mmap::map(&file)? };
        let index = SparseLineIndex::scan_initial(&mmap);
        Ok(Self {
            path: path.to_path_buf(),
            mmap: Arc::new(mmap),
            index,
        })
    }

    pub fn byte_len(&self) -> usize {
        self.mmap.len()
    }

    pub fn mmap_handle(&self) -> Arc<Mmap> {
        self.mmap.clone()
    }

    pub fn line_count(&self) -> usize {
        self.index.total_lines
    }

    /// Read a display slice for `line_idx`, capping extremely long single lines so
    /// minified/log lines never stall text shaping.
    pub fn line_display(&self, line_idx: usize, max_bytes: usize) -> String {
        let Some(range) = self.index.line_byte_range(&self.mmap, line_idx) else {
            return String::new();
        };
        let slice = &self.mmap[range];
        if slice.len() <= max_bytes {
            String::from_utf8_lossy(slice).into_owned()
        } else {
            let mut cut = max_bytes;
            while cut > 0 && (slice[cut] & 0b1100_0000) == 0b1000_0000 {
                cut -= 1;
            }
            format!(
                "{} …（此行共 {} 字节）",
                String::from_utf8_lossy(&slice[..cut]),
                slice.len()
            )
        }
    }

    /// Streaming case-sensitive or ASCII case-insensitive search returning matching line indices.
    pub fn search_lines(&self, query: &str, case_sensitive: bool, max_hits: usize) -> Vec<usize> {
        if query.is_empty() || max_hits == 0 {
            return Vec::new();
        }
        let mut results = Vec::new();
        let bytes = &self.mmap[..];
        let q_lower = query.to_lowercase();
        let mut line_idx = 0usize;
        let mut pos = 0usize;
        while pos <= bytes.len() && results.len() < max_hits {
            let end = match bytes[pos..].iter().position(|&b| b == b'\n') {
                Some(rel) => pos + rel,
                None => bytes.len(),
            };
            let line = String::from_utf8_lossy(&bytes[pos..end]);
            let matched = if case_sensitive {
                line.contains(query)
            } else {
                line.to_lowercase().contains(&q_lower)
            };
            if matched {
                results.push(line_idx);
            }
            if end == bytes.len() {
                break;
            }
            pos = end + 1;
            line_idx += 1;
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_index_handles_crlf_utf8_and_many_lines() {
        let mut data = Vec::new();
        for i in 0..1000 {
            data.extend_from_slice(format!("第{i}行 log message\r\n").as_bytes());
        }
        let init = SparseLineIndex::scan_initial(&data);
        assert!(!init.complete);
        assert_eq!(init.total_lines, INITIAL_SCAN_LINES);

        let cancel = AtomicBool::new(false);
        let full = SparseLineIndex::scan_full(&data, &cancel).unwrap();
        assert!(full.complete);
        assert_eq!(full.total_lines, 1001);

        let r0 = full.line_byte_range(&data, 0).unwrap();
        assert_eq!(std::str::from_utf8(&data[r0]).unwrap(), "第0行 log message");

        let r999 = full.line_byte_range(&data, 999).unwrap();
        assert_eq!(
            std::str::from_utf8(&data[r999]).unwrap(),
            "第999行 log message"
        );
    }
}
