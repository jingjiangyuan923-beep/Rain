//! High-performance virtualized GPUI code editor & large-log read-only view.
//!
//! Renders only the visible line window so both regular source files (with background
//! Tree-sitter highlights) and 100 MB (1M-line) `LargeFileView` logs paint smoothly.

#![cfg(feature = "ui")]

use crate::core::theme::{colors, font_size, fonts, radius, space};
use crate::editor::document::{DocumentBody, OpenDocument};
use crate::syntax::HighlightSpan;
use gpui::{div, prelude::*, px, rgb, rgba, SharedString};
use std::ops::Range;

pub const LINE_HEIGHT_PX: f32 = crate::core::editor_geometry::EDITOR_LINE_HEIGHT;

pub struct ViewportParams<'a> {
    pub scroll_line: usize,
    pub scroll_x_px: f32,
    pub visible_rows: usize,
    pub editor_focused: bool,
    pub find_matches: &'a [Range<usize>],
    pub active_find_match: Option<usize>,
    /// Gutter width from `core::editor_geometry::gutter_width`, shared with hit testing.
    pub gutter_w: f32,
}

#[derive(Debug, Clone, Default)]
pub struct FindBarState {
    pub visible: bool,
    pub show_replace: bool,
    pub query: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub focus_replace: bool,
    pub match_ranges: Vec<std::ops::Range<usize>>,
    pub active_match: usize,
    /// `(doc_id, buffer version)` that `match_ranges` were computed for.
    pub matches_for: Option<(u64, u64)>,
}

impl FindBarState {
    pub fn reset_matches(&mut self) {
        self.match_ranges.clear();
        self.active_match = 0;
        self.matches_for = None;
    }
}

/// Split a single line's UTF-8 text into syntax-colored segments clipped to `line_byte_start..line_byte_end`.
pub fn line_highlight_segments(
    line_text: &str,
    line_byte_start: usize,
    spans: &[HighlightSpan],
) -> Vec<(String, u32)> {
    if line_text.is_empty() {
        return vec![(" ".to_string(), colors::FG)];
    }
    let line_byte_end = line_byte_start + line_text.len();
    let start_idx = spans.partition_point(|s| s.range.end <= line_byte_start);
    let mut segments = Vec::new();
    let mut cursor = line_byte_start;

    for span in &spans[start_idx..] {
        if span.range.start >= line_byte_end {
            break;
        }
        let s = span.range.start.max(cursor).min(line_byte_end);
        let e = span.range.end.min(line_byte_end);
        if s > cursor {
            if let Some(plain) = line_text.get((cursor - line_byte_start)..(s - line_byte_start)) {
                if !plain.is_empty() {
                    segments.push((plain.to_string(), colors::FG));
                }
            }
        }
        if e > s {
            if let Some(colored) = line_text.get((s - line_byte_start)..(e - line_byte_start)) {
                if !colored.is_empty() {
                    segments.push((colored.to_string(), span.rgb));
                }
            }
            cursor = e;
        }
    }

    if cursor < line_byte_end {
        if let Some(tail) = line_text.get((cursor - line_byte_start)..) {
            if !tail.is_empty() {
                segments.push((tail.to_string(), colors::FG));
            }
        }
    }

    if segments.is_empty() {
        segments.push((line_text.to_string(), colors::FG));
    }
    segments
}

/// Render the virtualized code editor or large read-only log viewport.
/// Supports syntax highlights, inline selection, Find Bar highlights, zero-jitter caret overlay,
/// horizontal scrolling, and a subtle scrollbar indicator.
pub fn render_code_viewport(
    doc: &OpenDocument,
    params: ViewportParams<'_>,
    on_click_line: impl Fn(usize) -> gpui::Div + Copy,
) -> gpui::Div {
    let total_lines = match &doc.body {
        DocumentBody::Text { buffer, .. } => buffer.len_lines(),
        DocumentBody::LargeReadOnly(view) => view.line_count(),
        DocumentBody::FilePreview => 0,
    };

    let gutter_width = params.gutter_w;
    let first_line = params.scroll_line.min(total_lines.saturating_sub(1));
    let last_line = (first_line + params.visible_rows).min(total_lines);

    let (cursor_line_0, cursor_col_0, sel_range) = match &doc.body {
        DocumentBody::Text { buffer, .. } => {
            let (l, c) = buffer.cursor_line_col();
            (
                Some(l.saturating_sub(1)),
                c.saturating_sub(1),
                buffer.selection_range(),
            )
        }
        _ => (None, 0, 0..0),
    };

    let mut rows = div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .bg(rgb(colors::BG))
        .font_family(fonts::MONO_FAMILY)
        .text_size(px(font_size::CODE))
        .overflow_hidden();

    for line_idx in first_line..last_line {
        let is_cursor_line = cursor_line_0 == Some(line_idx);
        let mut row = on_click_line(line_idx)
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(LINE_HEIGHT_PX))
            .bg(if is_cursor_line && params.editor_focused {
                rgb(0x23262c)
            } else {
                rgb(colors::BG)
            });

        // Gutter line number (stays pinned during horizontal scroll)
        row = row.child(
            div()
                .w(px(gutter_width))
                .pr(px(space::XL))
                .flex_shrink_0()
                .text_right()
                .text_size(px(font_size::GUTTER))
                .text_color(if is_cursor_line {
                    rgb(colors::SECONDARY_TEXT)
                } else {
                    rgb(colors::DIM)
                })
                .child(format!("{}", line_idx + 1)),
        );

        // Code line content (horizontally shifted inside an overflow-hidden clip box)
        let mut code_cell = div()
            .flex()
            .flex_row()
            .items_center()
            .whitespace_nowrap()
            .ml(px(-params.scroll_x_px));

        match &doc.body {
            DocumentBody::Text {
                buffer, highlights, ..
            } => {
                let text = buffer.line_text(line_idx);
                let byte_range = buffer.line_byte_range(line_idx);
                let sel_local: Option<(usize, usize)> = if !sel_range.is_empty()
                    && sel_range.start < byte_range.end
                    && sel_range.end > byte_range.start
                {
                    let s = sel_range
                        .start
                        .saturating_sub(byte_range.start)
                        .min(text.len());
                    let e = sel_range
                        .end
                        .saturating_sub(byte_range.start)
                        .min(text.len());
                    if e > s {
                        Some((s, e))
                    } else {
                        None
                    }
                } else {
                    None
                };

                // Binary-search Find Bar matches overlapping this line.
                let mut line_finds: Vec<(usize, usize, bool)> = Vec::new();
                if !params.find_matches.is_empty() && !text.is_empty() {
                    let line_end_byte = byte_range.start + text.len();
                    let start_m = params
                        .find_matches
                        .partition_point(|r| r.end <= byte_range.start);
                    for (offset, mr) in params.find_matches[start_m..].iter().enumerate() {
                        if mr.start >= line_end_byte {
                            break;
                        }
                        let s = mr.start.saturating_sub(byte_range.start).min(text.len());
                        let e = mr.end.saturating_sub(byte_range.start).min(text.len());
                        if e > s {
                            let is_active = params.active_find_match == Some(start_m + offset);
                            line_finds.push((s, e, is_active));
                        }
                    }
                }

                let segments = line_highlight_segments(&text, byte_range.start, highlights);

                // Collect all local split boundaries (selection + find matches) and emit styled pieces.
                // Background priority: Selection > Active Find Match > Find Match > None.
                let mut styled_pieces: Vec<(String, u32, Option<u32>)> = Vec::new();
                let mut byte_pos = 0usize;
                for (seg_text, color) in segments {
                    let seg_len = if text.is_empty() { 0 } else { seg_text.len() };
                    let seg_end = byte_pos + seg_len;
                    if seg_len == 0 || (sel_local.is_none() && line_finds.is_empty()) {
                        styled_pieces.push((seg_text, color, None));
                        byte_pos = seg_end;
                        continue;
                    }
                    let mut cuts = vec![byte_pos, seg_end];
                    if let Some((ss, se)) = sel_local {
                        if ss > byte_pos && ss < seg_end {
                            cuts.push(ss);
                        }
                        if se > byte_pos && se < seg_end {
                            cuts.push(se);
                        }
                    }
                    for &(fs, fe, _) in &line_finds {
                        if fs > byte_pos && fs < seg_end {
                            cuts.push(fs);
                        }
                        if fe > byte_pos && fe < seg_end {
                            cuts.push(fe);
                        }
                    }
                    cuts.sort_unstable();
                    cuts.dedup();
                    for w in cuts.windows(2) {
                        let (a, b) = (w[0], w[1]);
                        if a >= b {
                            continue;
                        }
                        let Some(part) = seg_text.get((a - byte_pos)..(b - byte_pos)) else {
                            continue;
                        };
                        let bg = if sel_local
                            .map(|(ss, se)| a >= ss && b <= se)
                            .unwrap_or(false)
                        {
                            Some(colors::TEXT_SELECTION)
                        } else if line_finds
                            .iter()
                            .any(|&(fs, fe, act)| act && a >= fs && b <= fe)
                        {
                            Some(0x9c6e1e)
                        } else if line_finds.iter().any(|&(fs, fe, _)| a >= fs && b <= fe) {
                            Some(0x524424)
                        } else {
                            None
                        };
                        styled_pieces.push((part.to_string(), color, bg));
                    }
                    byte_pos = seg_end;
                }

                let push_piece =
                    |cell: gpui::Div, s: String, color: u32, bg: Option<u32>| -> gpui::Div {
                        let mut el = div().text_color(rgb(color)).child(SharedString::from(s));
                        if let Some(bg_rgb) = bg {
                            el = el.bg(rgb(bg_rgb));
                        }
                        cell.child(el)
                    };

                // Zero-width relative anchor + absolute 2px caret overlay so moving the cursor
                // NEVER shifts text to the right by 2 pixels!
                let make_caret = || {
                    div().relative().w(px(0.0)).h(px(LINE_HEIGHT_PX)).child(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(2.0))
                            .w(px(2.0))
                            .h(px(LINE_HEIGHT_PX - 4.0))
                            .bg(rgb(colors::ACCENT)),
                    )
                };

                if is_cursor_line && params.editor_focused {
                    let mut chars_seen = 0usize;
                    let mut caret_drawn = false;
                    for (seg_text, color, bg) in styled_pieces {
                        let seg_chars = if text.is_empty() {
                            0
                        } else {
                            seg_text.chars().count()
                        };
                        if !caret_drawn && cursor_col_0 <= chars_seen + seg_chars {
                            let local_char = cursor_col_0.saturating_sub(chars_seen);
                            let split_byte = seg_text
                                .char_indices()
                                .nth(local_char)
                                .map(|(b, _)| b)
                                .unwrap_or(seg_text.len());
                            let (before, after) = seg_text.split_at(split_byte);
                            if !before.is_empty() {
                                code_cell = push_piece(code_cell, before.to_string(), color, bg);
                            }
                            code_cell = code_cell.child(make_caret());
                            if !after.is_empty() {
                                code_cell = push_piece(code_cell, after.to_string(), color, bg);
                            }
                            caret_drawn = true;
                        } else {
                            code_cell = push_piece(code_cell, seg_text, color, bg);
                        }
                        chars_seen += seg_chars;
                    }
                    if !caret_drawn {
                        code_cell = code_cell.child(make_caret());
                    }
                } else {
                    for (seg_text, color, bg) in styled_pieces {
                        code_cell = push_piece(code_cell, seg_text, color, bg);
                    }
                }
            }
            DocumentBody::LargeReadOnly(view) => {
                let text = view.line_display(line_idx, 2048);
                code_cell = code_cell.child(div().text_color(rgb(colors::FG)).child(
                    SharedString::from(if text.is_empty() {
                        " ".to_string()
                    } else {
                        text
                    }),
                ));
            }
            DocumentBody::FilePreview => {}
        }

        row = row.child(div().flex().flex_1().overflow_hidden().child(code_cell));
        rows = rows.child(row);
    }

    // Subtle right-edge scrollbar indicator when document exceeds viewport height.
    if total_lines > params.visible_rows && params.visible_rows > 0 {
        let track_h = (params.visible_rows as f32 * LINE_HEIGHT_PX).max(40.0);
        let ratio = (params.visible_rows as f32 / total_lines as f32).clamp(0.06, 1.0);
        let thumb_h = (track_h * ratio).max(24.0);
        let max_scroll = total_lines.saturating_sub(params.visible_rows).max(1);
        let progress = (first_line as f32 / max_scroll as f32).clamp(0.0, 1.0);
        let thumb_top = progress * (track_h - thumb_h);
        rows = rows.child(
            div()
                .absolute()
                .right(px(2.0))
                .top(px(thumb_top))
                .w(px(5.0))
                .h(px(thumb_h))
                .rounded(px(radius::SM))
                .bg(rgba(0x9ca5b444)),
        );
    }

    rows
}
