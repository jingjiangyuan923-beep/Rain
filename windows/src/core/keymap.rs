//! Workspace shortcut table: maps a key chord in a focus context to a [`Command`].
//!
//! The table is GPUI-free so its routing rules are unit-tested, most importantly which
//! `Ctrl` chords stay with the integrated terminal (shells, vim and AI CLIs rely on
//! `Ctrl+C/D/P/R/W/A/E/U/K/L/Z`). Region-local keys such as caret movement or text-field
//! editing are handled by the focused region, not here.

use super::console_layout::{Axis, Direction};

/// A key press reduced to what the shortcut table cares about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyChord<'a> {
    /// GPUI key name, e.g. `"p"`, `"tab"`, `"f3"`, `` "`" ``.
    pub key: &'a str,
    /// The primary shortcut modifier: `Ctrl` on Windows/Linux, `Cmd` or `Ctrl` on macOS.
    pub primary: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Where keyboard focus is, as far as shortcut routing is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyContext {
    /// The integrated terminal: plain `Ctrl` chords belong to the shell.
    Terminal,
    /// Editor, explorer, find bar or project search.
    Workspace,
}

/// A workspace-level action reachable from a shortcut (and from menus).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    QuickOpen,
    GoToLine,
    OpenFolder,
    OpenProjectInNewWindow,
    OpenFile,
    Save,
    /// Close the active document tab, or the current terminal when no document is open.
    CloseTab,
    ToggleSidebar,
    ToggleTerminalPanel,
    ToggleTerminalMaximized,
    NewTerminal,
    SplitTerminal(Axis),
    ZoomTerminal,
    OpenSidePreview,
    CloseSidePreview,
    ToggleSideSource,
    ReloadSidePreview,
    FocusPane(Direction),
    CloseTerminal,
    /// Move focus between the terminal and the editor, revealing the terminal if hidden.
    ToggleTerminalFocus,
    Find,
    Replace,
    FindNext,
    FindPrevious,
    ProjectFind,
    ProjectReplace,
    TogglePreview,
    NextTab,
    PreviousTab,
    Quit,
}

/// Resolve a key chord to a workspace command, or `None` when the focused region should
/// handle the key itself.
pub fn resolve(chord: KeyChord<'_>, context: KeyContext) -> Option<Command> {
    let KeyChord {
        key,
        primary,
        shift,
        alt,
    } = chord;

    if primary && alt && !shift {
        match key {
            "o" => return Some(Command::OpenSidePreview),
            "r" if context == KeyContext::Terminal => return Some(Command::ReloadSidePreview),
            "v" if context == KeyContext::Terminal => return Some(Command::ToggleSideSource),
            _ => {}
        }
    }
    if primary && alt && !shift && context == KeyContext::Terminal {
        return Some(Command::FocusPane(match key {
            "left" => Direction::Left,
            "right" => Direction::Right,
            "up" => Direction::Up,
            "down" => Direction::Down,
            _ => return None,
        }));
    }
    if primary && !alt {
        return match context {
            KeyContext::Terminal => terminal_binding(key, shift),
            KeyContext::Workspace => workspace_binding(key, shift),
        };
    }
    if alt && !primary {
        // Alt+F / Alt+R mirror macOS Rain's ⌥F / ⌥R project search shortcuts.
        return match key {
            "f" => Some(Command::ProjectFind),
            "r" => Some(Command::ProjectReplace),
            _ => fallback_binding(key, shift),
        };
    }
    if !primary && !alt {
        return fallback_binding(key, shift);
    }
    None
}

/// Shortcuts that work without the primary modifier in every context.
fn fallback_binding(key: &str, shift: bool) -> Option<Command> {
    (key == "f3").then_some(if shift {
        Command::FindPrevious
    } else {
        Command::FindNext
    })
}

/// `Ctrl` chords while the terminal is focused: a few layout toggles are kept, every other
/// plain `Ctrl` chord goes to the shell, and `Ctrl+Shift` chords (which shells cannot
/// distinguish from plain `Ctrl`) fall through to the workspace table.
fn terminal_binding(key: &str, shift: bool) -> Option<Command> {
    match (key, shift) {
        ("b", false) => Some(Command::ToggleSidebar),
        ("j", false) => Some(Command::ToggleTerminalPanel),
        ("t", false) => Some(Command::NewTerminal),
        ("`", false) => Some(Command::ToggleTerminalFocus),
        (_, false) => None,
        // Ctrl+Shift+C / Ctrl+Shift+V are the terminal's own copy / paste. Ctrl+Shift+Tab stays
        // with the terminal too, matching plain Ctrl+Tab.
        ("c" | "v" | "tab", true) => None,
        (_, true) => workspace_binding(key, true),
    }
}

/// The full workspace shortcut table (editor, explorer, find bar, project search).
fn workspace_binding(key: &str, shift: bool) -> Option<Command> {
    let command = match (key, shift) {
        ("p", _) => Command::QuickOpen,
        ("g", false) => Command::GoToLine,
        ("o", false) => Command::OpenFolder,
        ("o", true) => Command::OpenFile,
        ("n", false) => Command::OpenProjectInNewWindow,
        ("s", false) => Command::Save,
        ("w", false) => Command::CloseTab,
        ("w", true) => Command::CloseTerminal,
        ("b", false) => Command::ToggleSidebar,
        ("b", true) => Command::CloseSidePreview,
        ("j", false) => Command::ToggleTerminalPanel,
        ("j", true) => Command::ToggleTerminalMaximized,
        ("t", _) => Command::NewTerminal,
        ("e", true) => Command::SplitTerminal(Axis::Down),
        ("enter", true) => Command::ZoomTerminal,
        ("d", _) => Command::SplitTerminal(Axis::Right),
        ("`", false) => Command::ToggleTerminalFocus,
        ("f", false) => Command::Find,
        ("r" | "h", false) => Command::Replace,
        ("f", true) => Command::ProjectFind,
        ("h", true) => Command::ProjectReplace,
        ("v", true) => Command::TogglePreview,
        ("tab", false) => Command::NextTab,
        ("tab", true) => Command::PreviousTab,
        ("q", false) => Command::Quit,
        _ => return None,
    };
    Some(command)
}

/// Parse a `Go to Line` input string (`"42"` or `"42:10"`) into 1-based `(line, col)`.
pub fn parse_goto_line_col(input: &str) -> Option<(usize, usize)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.split(':');
    let line = parts.next()?.trim().parse::<usize>().ok()?;
    let col = match parts.next() {
        Some(raw) => raw.trim().parse::<usize>().ok()?,
        None => 1,
    };
    if line >= 1 && col >= 1 && parts.next().is_none() {
        Some((line, col))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctrl(key: &str) -> KeyChord<'_> {
        KeyChord {
            key,
            primary: true,
            shift: false,
            alt: false,
        }
    }

    fn ctrl_shift(key: &str) -> KeyChord<'_> {
        KeyChord {
            shift: true,
            ..ctrl(key)
        }
    }

    fn plain(key: &str) -> KeyChord<'_> {
        KeyChord {
            key,
            primary: false,
            shift: false,
            alt: false,
        }
    }

    #[test]
    fn terminal_keeps_shell_control_chords() {
        for key in [
            "c", "d", "p", "r", "w", "a", "e", "u", "k", "l", "z", "s", "q", "v", "f", "h", "g",
            "o", "n", "tab",
        ] {
            assert_eq!(
                resolve(ctrl(key), KeyContext::Terminal),
                None,
                "Ctrl+{key} must stay with the shell"
            );
        }
    }

    #[test]
    fn terminal_keeps_layout_toggles_without_number_shortcuts() {
        let t = KeyContext::Terminal;
        assert_eq!(resolve(ctrl("b"), t), Some(Command::ToggleSidebar));
        assert_eq!(resolve(ctrl("j"), t), Some(Command::ToggleTerminalPanel));
        assert_eq!(resolve(ctrl("t"), t), Some(Command::NewTerminal));
        assert_eq!(resolve(ctrl("`"), t), Some(Command::ToggleTerminalFocus));
        assert_eq!(resolve(ctrl("1"), t), None);
        assert_eq!(resolve(ctrl("9"), t), None);
    }

    #[test]
    fn terminal_routes_ctrl_shift_chords_to_workspace_except_copy_paste() {
        let t = KeyContext::Terminal;
        assert_eq!(resolve(ctrl_shift("c"), t), None);
        assert_eq!(resolve(ctrl_shift("v"), t), None);
        assert_eq!(resolve(ctrl_shift("tab"), t), None);
        assert_eq!(resolve(ctrl_shift("p"), t), Some(Command::QuickOpen));
        assert_eq!(resolve(ctrl_shift("o"), t), Some(Command::OpenFile));
        assert_eq!(resolve(ctrl_shift("w"), t), Some(Command::CloseTerminal));
        assert_eq!(
            resolve(ctrl_shift("d"), t),
            Some(Command::SplitTerminal(Axis::Right))
        );
        assert_eq!(
            resolve(ctrl_shift("j"), t),
            Some(Command::ToggleTerminalMaximized)
        );
        assert_eq!(resolve(ctrl_shift("t"), t), Some(Command::NewTerminal));
        assert_eq!(resolve(ctrl_shift("f"), t), Some(Command::ProjectFind));
        assert_eq!(resolve(ctrl_shift("h"), t), Some(Command::ProjectReplace));
    }

    #[test]
    fn ctrl_shift_w_closes_terminal_from_any_context() {
        for context in [KeyContext::Terminal, KeyContext::Workspace] {
            assert_eq!(
                resolve(ctrl_shift("w"), context),
                Some(Command::CloseTerminal)
            );
        }
        assert_eq!(
            resolve(ctrl("w"), KeyContext::Workspace),
            Some(Command::CloseTab)
        );
    }

    #[test]
    fn workspace_table_covers_documented_shortcuts() {
        let w = KeyContext::Workspace;
        assert_eq!(resolve(ctrl("p"), w), Some(Command::QuickOpen));
        assert_eq!(resolve(ctrl_shift("p"), w), Some(Command::QuickOpen));
        assert_eq!(resolve(ctrl("g"), w), Some(Command::GoToLine));
        assert_eq!(resolve(ctrl("o"), w), Some(Command::OpenFolder));
        assert_eq!(resolve(ctrl_shift("o"), w), Some(Command::OpenFile));
        assert_eq!(resolve(ctrl("n"), w), Some(Command::OpenProjectInNewWindow));
        assert_eq!(resolve(ctrl("s"), w), Some(Command::Save));
        assert_eq!(resolve(ctrl("f"), w), Some(Command::Find));
        assert_eq!(resolve(ctrl("h"), w), Some(Command::Replace));
        assert_eq!(resolve(ctrl("r"), w), Some(Command::Replace));
        assert_eq!(resolve(ctrl_shift("f"), w), Some(Command::ProjectFind));
        assert_eq!(resolve(ctrl_shift("h"), w), Some(Command::ProjectReplace));
        assert_eq!(resolve(ctrl_shift("v"), w), Some(Command::TogglePreview));
        assert_eq!(resolve(ctrl("tab"), w), Some(Command::NextTab));
        assert_eq!(resolve(ctrl_shift("tab"), w), Some(Command::PreviousTab));
        assert_eq!(resolve(ctrl("`"), w), Some(Command::ToggleTerminalFocus));
        assert_eq!(
            resolve(ctrl("d"), w),
            Some(Command::SplitTerminal(Axis::Right))
        );
        assert_eq!(resolve(ctrl("q"), w), Some(Command::Quit));
        assert_eq!(resolve(ctrl("3"), w), None);
    }

    #[test]
    fn editing_chords_are_left_to_the_focused_region() {
        let w = KeyContext::Workspace;
        for key in [
            "a",
            "c",
            "x",
            "v",
            "z",
            "y",
            "left",
            "home",
            "backspace",
            "0",
        ] {
            assert_eq!(resolve(ctrl(key), w), None, "Ctrl+{key}");
        }
        assert_eq!(resolve(plain("a"), w), None);
    }

    #[test]
    fn f3_and_alt_shortcuts_work_everywhere() {
        for context in [KeyContext::Terminal, KeyContext::Workspace] {
            assert_eq!(resolve(plain("f3"), context), Some(Command::FindNext));
            let shift_f3 = KeyChord {
                shift: true,
                ..plain("f3")
            };
            assert_eq!(resolve(shift_f3, context), Some(Command::FindPrevious));
            let alt = |key| KeyChord {
                alt: true,
                ..plain(key)
            };
            assert_eq!(resolve(alt("f"), context), Some(Command::ProjectFind));
            assert_eq!(resolve(alt("r"), context), Some(Command::ProjectReplace));
            assert_eq!(resolve(alt("b"), context), None);
        }
    }

    #[test]
    fn terminal_split_zoom_and_focus() {
        let t = KeyContext::Terminal;
        assert_eq!(
            resolve(ctrl_shift("e"), t),
            Some(Command::SplitTerminal(Axis::Down))
        );
        assert_eq!(resolve(ctrl_shift("enter"), t), Some(Command::ZoomTerminal));
        for (key, dir) in [
            ("left", Direction::Left),
            ("right", Direction::Right),
            ("up", Direction::Up),
            ("down", Direction::Down),
        ] {
            let chord = KeyChord {
                alt: true,
                ..ctrl(key)
            };
            assert_eq!(resolve(chord, t), Some(Command::FocusPane(dir)));
            assert_eq!(resolve(chord, KeyContext::Workspace), None);
        }
    }

    #[test]
    fn side_preview_does_not_replace_terminal_paste_or_history() {
        let t = KeyContext::Terminal;
        for (key, cmd) in [
            ("o", Command::OpenSidePreview),
            ("v", Command::ToggleSideSource),
            ("r", Command::ReloadSidePreview),
        ] {
            assert_eq!(
                resolve(
                    KeyChord {
                        alt: true,
                        ..ctrl(key)
                    },
                    t
                ),
                Some(cmd)
            );
            assert_eq!(resolve(ctrl(key), t), None);
        }
        assert_eq!(resolve(ctrl_shift("b"), t), Some(Command::CloseSidePreview));
        assert_eq!(resolve(ctrl_shift("v"), t), None);
    }

    #[test]
    fn unrelated_ctrl_alt_chords_are_not_shortcuts() {
        let chord = KeyChord {
            alt: true,
            ..ctrl("p")
        };
        assert_eq!(resolve(chord, KeyContext::Workspace), None);
        let chord = KeyChord {
            alt: true,
            ..ctrl("f3")
        };
        assert_eq!(resolve(chord, KeyContext::Workspace), None);
    }

    #[test]
    fn parses_goto_line_and_column_expressions() {
        assert_eq!(parse_goto_line_col("42"), Some((42, 1)));
        assert_eq!(parse_goto_line_col(" 42 : 10 "), Some((42, 10)));
        assert_eq!(parse_goto_line_col("0"), None);
        assert_eq!(parse_goto_line_col("1:0"), None);
        assert_eq!(parse_goto_line_col("1:2:3"), None);
        assert_eq!(parse_goto_line_col(""), None);
        assert_eq!(parse_goto_line_col("abc"), None);
    }
}
