//! Recognize local file references at a terminal cell, without opening URLs or running commands.

use crate::core::formats::FileFormats;
use crate::terminal::session::RenderCell;
use std::path::{Path, PathBuf};

pub fn supported(path: &Path) -> bool {
    FileFormats::is_markdown(path) || FileFormats::is_image(path, false)
}

pub fn path_at(row: &[RenderCell], col: usize, cwd: &Path) -> Option<PathBuf> {
    let hit = row.get(col)?;
    let mut text = String::new();
    let mut offset = 0;
    for (idx, cell) in row.iter().enumerate() {
        if !cell.wide_spacer {
            if idx <= col {
                offset = text.len();
            }
            text.push(cell.ch);
        }
    }
    if hit.ch.is_whitespace() && !hit.wide_spacer {
        return None;
    }
    local_path(&text, offset, cwd)
}

fn local_path(text: &str, offset: usize, cwd: &Path) -> Option<PathBuf> {
    let delim = |c: char| c.is_whitespace() || "\u{22}'`<>[]()，。".contains(c);
    let left = text.get(..offset)?;
    let right = text.get(offset..)?;
    let mut value = None;
    for quote in ['\u{22}', '\u{27}', '`'] {
        if left.matches(quote).count() % 2 == 1 {
            if let (Some(start), Some(end)) = (left.rfind(quote), right.find(quote)) {
                value = text.get(start + 1..offset + end);
                break;
            }
        }
    }
    let raw = value.unwrap_or_else(|| {
        let start = left.rfind(delim).map_or(0, |i| {
            i + left[i..].chars().next().map_or(0, char::len_utf8)
        });
        let end = offset + right.find(delim).unwrap_or(right.len());
        text.get(start..end).unwrap_or_default()
    });
    let mut name = raw.trim_end_matches([',', '.', ':', ';', '!']);
    while let Some((base, suffix)) = name.rsplit_once(':') {
        if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
            break;
        }
        name = base;
    }
    if name.contains("://")
        || name.starts_with(r"\\")
        || name.starts_with("//")
        || name.chars().any(char::is_control)
    {
        return None;
    }
    let file = Path::new(name);
    supported(file).then(|| cwd.join(file))
}

pub fn preview_width(available: f32, preferred: Option<f32>) -> f32 {
    if available < 500. {
        return 0.;
    }
    preferred
        .unwrap_or(available * 0.40)
        .clamp(220., available - 260.)
        .round()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicked_paths_respect_quotes_utf8_and_location_suffixes() {
        let dir = Path::new("project");
        for (line, word, want) in [
            ("输出 '我的 图.png' 完成", "图", "我的 图.png"),
            ("see [file](docs/readme.MD:7:4)", "read", "docs/readme.MD"),
            (r#"open "C:\My Files\图.JPG""#, "JPG", r"C:\My Files\图.JPG"),
            ("a.md b.png", "png", "b.png"),
        ] {
            assert_eq!(
                local_path(line, line.find(word).unwrap(), dir),
                Some(dir.join(want))
            );
        }
        for bad in [
            "https://host/x.md",
            r"\\server\a.png",
            "run.cmd",
            "main.rs",
            "//host/x.png",
        ] {
            assert_eq!(local_path(bad, 2, dir), None);
        }
    }

    #[test]
    fn preview_leaves_room_for_terminal_and_recovers_after_resize() {
        assert_eq!(preview_width(499., None), 0.);
        assert_eq!(preview_width(1000., None), 400.);
        assert_eq!(preview_width(600., Some(600.)), 340.);
        assert_eq!(preview_width(1200., Some(600.)), 600.);
    }
}
