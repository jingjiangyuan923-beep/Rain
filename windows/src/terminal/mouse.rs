//! xterm mouse reports for TUI apps that enable mouse tracking (vim, htop, lazygit, ...).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButtonCode {
    Left = 0,
    Middle = 1,
    Right = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseReport {
    Press(MouseButtonCode),
    Release(MouseButtonCode),
    Drag(MouseButtonCode),
    WheelUp,
    WheelDown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseMods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl MouseMods {
    fn bits(self) -> u8 {
        (self.shift as u8) * 4 + (self.alt as u8) * 8 + (self.ctrl as u8) * 16
    }
}

/// Highest 1-based coordinate the legacy (non-SGR) encoding can carry.
const LEGACY_MAX_COORD: usize = 223;

/// Encode a report at 0-based cell `(col, row)`. `sgr` selects `CSI < b ; x ; y M/m`; otherwise
/// the legacy `CSI M b x y` form is used, which cannot address cells past column/row 223.
pub fn encode_mouse(
    report: MouseReport,
    col: usize,
    row: usize,
    mods: MouseMods,
    sgr: bool,
) -> Option<Vec<u8>> {
    let (code, release) = match report {
        MouseReport::Press(b) => (b as u8, false),
        MouseReport::Release(b) => (b as u8, true),
        MouseReport::Drag(b) => (b as u8 + 32, false),
        MouseReport::WheelUp => (64, false),
        MouseReport::WheelDown => (65, false),
    };
    let (x, y) = (col + 1, row + 1);
    if sgr {
        let suffix = if release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{};{x};{y}{suffix}", code + mods.bits()).into_bytes());
    }
    if x > LEGACY_MAX_COORD || y > LEGACY_MAX_COORD {
        return None;
    }
    // Legacy releases do not say which button was released.
    let code = if release { 3 } else { code } + mods.bits();
    Some(vec![
        0x1b,
        b'[',
        b'M',
        32 + code,
        32 + x as u8,
        32 + y as u8,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: MouseMods = MouseMods {
        shift: false,
        alt: false,
        ctrl: false,
    };

    fn sgr(report: MouseReport, col: usize, row: usize, mods: MouseMods) -> String {
        String::from_utf8(encode_mouse(report, col, row, mods, true).unwrap()).unwrap()
    }

    #[test]
    fn sgr_press_release_and_drag() {
        let left = MouseButtonCode::Left;
        assert_eq!(sgr(MouseReport::Press(left), 0, 0, NONE), "\x1b[<0;1;1M");
        assert_eq!(sgr(MouseReport::Release(left), 9, 4, NONE), "\x1b[<0;10;5m");
        assert_eq!(sgr(MouseReport::Drag(left), 2, 3, NONE), "\x1b[<32;3;4M");
        assert_eq!(
            sgr(MouseReport::Press(MouseButtonCode::Right), 0, 0, NONE),
            "\x1b[<2;1;1M"
        );
    }

    #[test]
    fn sgr_wheel_and_modifiers() {
        assert_eq!(sgr(MouseReport::WheelUp, 4, 7, NONE), "\x1b[<64;5;8M");
        let ctrl_shift = MouseMods {
            shift: true,
            ctrl: true,
            ..NONE
        };
        assert_eq!(
            sgr(MouseReport::WheelDown, 0, 0, ctrl_shift),
            "\x1b[<85;1;1M"
        );
        let alt = MouseMods { alt: true, ..NONE };
        assert_eq!(
            sgr(MouseReport::Press(MouseButtonCode::Middle), 0, 0, alt),
            "\x1b[<9;1;1M"
        );
    }

    #[test]
    fn sgr_supports_large_coordinates() {
        assert_eq!(sgr(MouseReport::WheelUp, 299, 0, NONE), "\x1b[<64;300;1M");
    }

    #[test]
    fn legacy_encoding_offsets_by_32_and_rejects_far_cells() {
        let press = encode_mouse(MouseReport::Press(MouseButtonCode::Left), 0, 1, NONE, false);
        assert_eq!(press, Some(vec![0x1b, b'[', b'M', 32, 33, 34]));
        let release = encode_mouse(
            MouseReport::Release(MouseButtonCode::Right),
            2,
            2,
            NONE,
            false,
        );
        assert_eq!(release, Some(vec![0x1b, b'[', b'M', 35, 35, 35]));
        assert_eq!(
            encode_mouse(MouseReport::WheelUp, 223, 0, NONE, false),
            None
        );
        assert!(encode_mouse(MouseReport::WheelUp, 222, 222, NONE, false).is_some());
    }
}
