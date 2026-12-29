//! Unified scroll-wheel delta conversion shared across editor, explorer, project search,
//! quick-open palette, and integrated terminal.
//!
//! In GPUI, `ScrollDelta::Lines(delta)` is *already* scaled by the OS wheel line/char count on
//! Windows (`SPI_GETWHEELSCROLLLINES`, default 3 lines per wheel detent, and
//! `SPI_GETWHEELSCROLLCHARS`, default 3 chars per horizontal/Shift+wheel detent). Multiplying
//! `Lines` by another `3.0` would jump 9 lines per notch. Keeping the conversion here guarantees
//! every scrollable surface moves at the exact OS-configured rate.

/// Logical pixels scrolled horizontally per character-unit of `WheelDelta::Lines`.
pub const HORIZONTAL_WHEEL_STEP_PX: f32 = 28.0;

/// Platform-neutral scroll delta mirroring `gpui::ScrollDelta` without depending on GPUI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WheelDelta {
    /// Discrete wheel delta already expressed in lines (`y`) and character steps (`x`).
    Lines { x: f32, y: f32 },
    /// High-precision pixel delta from touchpads or smooth-scrolling devices.
    Pixels { x: f32, y: f32 },
}

/// Convert a vertical scroll delta into a signed top-down row offset delta
/// (`> 0` scrolls downward toward higher row indices; `< 0` scrolls upward toward row 0).
pub fn scroll_row_delta(delta: WheelDelta, row_height_px: f32) -> isize {
    match delta {
        WheelDelta::Lines { y, .. } => (-y).round() as isize,
        WheelDelta::Pixels { y, .. } => {
            if row_height_px <= 0.0 {
                0
            } else {
                (-y / row_height_px).round() as isize
            }
        }
    }
}

/// Convert a 2D scroll event into `(dx_px, dy_lines)` for the code editor viewport.
///
/// - Positive `dx_px` pans right; positive `dy_lines` scrolls down.
/// - Holding `Shift` redirects vertical wheel movement into horizontal panning on platforms
///   that do not already remap `Shift + WM_MOUSEWHEEL` onto the `x` axis.
pub fn scroll_editor_delta(
    delta: WheelDelta,
    shift_held: bool,
    line_height_px: f32,
) -> (f32, isize) {
    match delta {
        WheelDelta::Lines { x, y } => {
            if shift_held && y.abs() > x.abs() {
                (-y * HORIZONTAL_WHEEL_STEP_PX, 0)
            } else {
                (-x * HORIZONTAL_WHEEL_STEP_PX, (-y).round() as isize)
            }
        }
        WheelDelta::Pixels { x, y } => {
            if shift_held && y.abs() > x.abs() {
                (-y, 0)
            } else {
                let dy = if line_height_px <= 0.0 {
                    0
                } else {
                    (-y / line_height_px).round() as isize
                };
                (-x, dy)
            }
        }
    }
}

/// Convert a scroll delta into `alacritty_terminal` scrollback lines
/// (`> 0` scrolls UP into older history; `< 0` scrolls DOWN toward the live prompt).
pub fn scroll_terminal_lines(delta: WheelDelta, line_height_px: f32) -> i32 {
    match delta {
        WheelDelta::Lines { y, .. } => y.round() as i32,
        WheelDelta::Pixels { y, .. } => {
            if line_height_px <= 0.0 {
                0
            } else {
                (y / line_height_px).round() as i32
            }
        }
    }
}

/// Apply `delta_rows` to `current_offset`, clamped to `0..=total_rows.saturating_sub(visible_rows)`.
pub fn clamp_scroll_offset(
    current_offset: usize,
    delta_rows: isize,
    total_rows: usize,
    visible_rows: usize,
) -> usize {
    let max_scroll = total_rows.saturating_sub(visible_rows.max(1));
    if delta_rows >= 0 {
        current_offset
            .saturating_add(delta_rows as usize)
            .min(max_scroll)
    } else {
        current_offset
            .saturating_sub(delta_rows.unsigned_abs())
            .min(max_scroll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_line_delta_is_not_multiplied_a_second_time() {
        // On Windows, 1 wheel notch down arrives from GPUI as Lines { x: 0.0, y: -3.0 }.
        let one_notch_down = WheelDelta::Lines { x: 0.0, y: -3.0 };
        assert_eq!(scroll_row_delta(one_notch_down, 28.0), 3);
        assert_eq!(scroll_editor_delta(one_notch_down, false, 22.0), (0.0, 3));
        assert_eq!(scroll_terminal_lines(one_notch_down, 19.5), -3);

        let one_notch_up = WheelDelta::Lines { x: 0.0, y: 3.0 };
        assert_eq!(scroll_row_delta(one_notch_up, 28.0), -3);
        assert_eq!(scroll_editor_delta(one_notch_up, false, 22.0), (0.0, -3));
        assert_eq!(scroll_terminal_lines(one_notch_up, 19.5), 3);
    }

    #[test]
    fn pixel_delta_scales_by_target_row_height() {
        let trackpad_down = WheelDelta::Pixels { x: -12.0, y: -44.0 };
        assert_eq!(scroll_editor_delta(trackpad_down, false, 22.0), (12.0, 2));
        assert_eq!(scroll_row_delta(trackpad_down, 28.0), 2);
        assert_eq!(scroll_row_delta(trackpad_down, 44.0), 1);
        assert_eq!(scroll_terminal_lines(trackpad_down, 22.0), -2);
    }

    #[test]
    fn shift_wheel_pans_horizontally_on_both_windows_and_macos() {
        // Windows GPUI remaps Shift+WM_MOUSEWHEEL into Lines.x = -3.0, y = 0.0.
        let win_shift = WheelDelta::Lines { x: -3.0, y: 0.0 };
        assert_eq!(
            scroll_editor_delta(win_shift, true, 22.0),
            (3.0 * HORIZONTAL_WHEEL_STEP_PX, 0)
        );

        // macOS discrete wheel keeps Shift+wheel in Lines.y.
        let mac_shift = WheelDelta::Lines { x: 0.0, y: -2.0 };
        assert_eq!(
            scroll_editor_delta(mac_shift, true, 22.0),
            (2.0 * HORIZONTAL_WHEEL_STEP_PX, 0)
        );
    }

    #[test]
    fn clamp_scroll_offset_bounds_correctly() {
        assert_eq!(clamp_scroll_offset(0, -3, 100, 20), 0);
        assert_eq!(clamp_scroll_offset(10, 3, 100, 20), 13);
        assert_eq!(clamp_scroll_offset(79, 5, 100, 20), 80);
        assert_eq!(clamp_scroll_offset(5, 3, 8, 20), 0);
    }
}
