//! Local working-directory announcements omitted by alacritty_terminal's grid events.
use alacritty_terminal::vte::Perform;
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct DirectoryReports(pub Option<PathBuf>);

impl Perform for DirectoryReports {
    fn osc_dispatch(&mut self, params: &[&[u8]], _: bool) {
        if let Some(dir) = local_directory(params) {
            self.0 = Some(dir);
        }
    }
}

fn local_directory(params: &[&[u8]]) -> Option<PathBuf> {
    let path = match params {
        [b"9", b"9", parts @ ..] => String::from_utf8(parts.join(&b';'))
            .ok()?
            .trim_matches('"')
            .to_owned(),
        [b"7", url] => {
            let uri = std::str::from_utf8(url).ok()?;
            let encoded = uri
                .strip_prefix("file:///")
                .or_else(|| uri.strip_prefix("file://localhost/"))?;
            let mut bytes = Vec::with_capacity(encoded.len());
            let mut it = encoded.bytes();
            while let Some(b) = it.next() {
                bytes.push(if b == b'%' {
                    let hi = (it.next()? as char).to_digit(16)?;
                    let lo = (it.next()? as char).to_digit(16)?;
                    (hi * 16 + lo) as u8
                } else {
                    b
                });
            }
            String::from_utf8(bytes).ok()?
        }
        _ => return None,
    };
    // Ignore remote hosts, device paths, drive-relative paths and embedded controls.
    let [drive, b':', b'/' | b'\\', ..] = path.as_bytes() else {
        return None;
    };
    if !drive.is_ascii_alphabetic() || path.chars().any(char::is_control) || path[2..].contains(':')
    {
        return None;
    }
    Some(PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::vte::Parser;
    #[test]
    fn follows_local_directory_reports_across_read_boundaries() {
        let mut parser = Parser::new();
        let mut cwd = DirectoryReports::default();
        parser.advance(&mut cwd, b"prompt\x1b]9;9;\"C:\\code;");
        parser.advance(&mut cwd, b"src\"\x07");
        assert_eq!(cwd.0.take(), Some(PathBuf::from(r"C:\code;src")));
        parser.advance(&mut cwd, b"\x1b]7;file:///D:/My%20Docs/%E5%9B%BE\x1b\\");
        assert_eq!(cwd.0.take(), Some(PathBuf::from("D:/My Docs/图")));
    }
    #[test]
    fn rejects_network_relative_and_malformed_reports() {
        for uri in [
            "file://remote/C:/foo",
            "file:///C:relative",
            "file:///D:/%00",
            "file:///D:/%zz",
            "file:////server/foo",
        ] {
            assert_eq!(local_directory(&[b"7", uri.as_bytes()]), None);
        }
        assert_eq!(local_directory(&[b"9", b"9", br"\\server\share"]), None);
    }
}
