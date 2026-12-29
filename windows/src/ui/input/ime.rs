//! Windows 11 TSF / macOS IME composition and candidate window positioning (`EntityInputHandler`).

use crate::editor::view::LINE_HEIGHT_PX;
use crate::terminal::view::{TERM_CHAR_WIDTH_PX, TERM_LINE_HEIGHT_PX};
use crate::ui::state::{FocusRegion, ModalKind, TOP_BAR_H};
use crate::ui::workspace::geometry::{
    BREADCRUMB_H, FIND_BAR_H, MIN_EDITOR_W, SPLITTER_W, STATUS_BAR_H, TAB_STRIP_H,
};
use crate::ui::workspace::RioWorkspace;
use gpui::{
    point, px, size, Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window,
};

impl RioWorkspace {
    /// Commits text delivered by GPUI's `EntityInputHandler` (Win11 TSF / macOS Chinese IME).
    pub(super) fn commit_text_input(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(ref mut modal) = self.modal {
            let mut reset_quick_sel = false;
            let target = match modal {
                ModalKind::QuickOpen { input, .. } => {
                    reset_quick_sel = true;
                    Some(input)
                }
                ModalKind::GoToLine { input, .. }
                | ModalKind::Stocks { input, .. }
                | ModalKind::NewEntry { input, .. }
                | ModalKind::RenameEntry { input, .. }
                | ModalKind::RenameTerminal { input, .. } => Some(input),
                _ => None,
            };
            if let Some(buf) = target {
                if self.modal_select_all {
                    buf.clear();
                    self.modal_select_all = false;
                }
                buf.push_str(text);
            }
            if reset_quick_sel {
                if let ModalKind::QuickOpen { selected, .. } = modal {
                    *selected = 0;
                }
            }
            return;
        }
        match self.focus_region {
            FocusRegion::Editor => {
                if let Some(doc_id) = self.store.active_id {
                    let s = text.to_string();
                    self.apply_editor_mutation(doc_id, |buf| buf.replace_selection(&s));
                }
            }
            FocusRegion::Terminal => {
                if let Some(&id) = self.console_layout.current() {
                    if let Some(term) = self.terminals.get_mut(&id) {
                        term.scroll_to_bottom();
                        term.write_input(text.as_bytes());
                    }
                }
            }
            FocusRegion::FindBar => {
                if self.find_bar.focus_replace {
                    if self.find_bar_select_all {
                        self.find_bar.replacement.clear();
                        self.find_bar_select_all = false;
                    }
                    self.find_bar.replacement.push_str(text);
                } else {
                    if self.find_bar_select_all {
                        self.find_bar.query.clear();
                        self.find_bar_select_all = false;
                    }
                    self.find_bar.query.push_str(text);
                    self.refresh_find_matches();
                }
            }
            FocusRegion::ProjectSearch => {
                if self.search_svc.focus_replace {
                    self.search_svc.replacement.push_str(text);
                } else {
                    self.search_svc.query.push_str(text);
                    self.search_svc.schedule_debounced();
                }
            }
            FocusRegion::Explorer | FocusRegion::Modal => {}
        }
    }

    /// Screen-space cursor anchor for Win11 TSF / macOS Chinese IME candidate window positioning.
    pub(in crate::ui) fn ime_anchor_xy(&self) -> (f32, f32) {
        let (win_w, win_h) = self.window_size;
        let side_w = self
            .active_sidebar_layout()
            .width((win_w - MIN_EDITOR_W).max(0.0));
        let side_rule = if side_w > 0.0 { SPLITTER_W } else { 0.0 };
        if self.modal.is_some() {
            return ((win_w - 380.0) * 0.5 + 20.0, win_h * 0.5);
        }
        match self.focus_region {
            FocusRegion::Editor => {
                let (line_1, col_1) = self
                    .store
                    .active()
                    .and_then(|d| d.text_buffer())
                    .map(|b| b.cursor_line_col())
                    .unwrap_or((1, 1));
                let scroll = self
                    .store
                    .active_id
                    .and_then(|id| self.editor_scroll_lines.get(&id).copied())
                    .unwrap_or(0);
                let vis_row = line_1.saturating_sub(1).saturating_sub(scroll) as f32;
                let x = (side_w + side_rule + 68.0 + col_1.saturating_sub(1) as f32 * 9.2)
                    .min(win_w - 40.0);
                let y = (TOP_BAR_H + TAB_STRIP_H + BREADCRUMB_H + vis_row * LINE_HEIGHT_PX)
                    .min(win_h - 60.0);
                (x, y)
            }
            FocusRegion::Terminal => {
                let avail_h = (win_h - TOP_BAR_H - STATUS_BAR_H).max(0.0);
                let term_h = self.terminal_layout.height(avail_h);
                let term_top = (win_h - STATUS_BAR_H - term_h + 32.0 + 6.0).max(40.0);
                let right_w = (win_w - side_w - side_rule).max(200.0);
                let split_offset = if let Some(split) = self.console_layout.split() {
                    if self.console_layout.current() == Some(&split.right) {
                        self.terminal_split_x(right_w) + 3.0
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                let (col, row) = self
                    .console_layout
                    .current()
                    .and_then(|id| self.term_snapshots.get(id))
                    .map(|s| (s.cursor_col as f32, s.cursor_row as f32))
                    .unwrap_or((0.0, 0.0));
                let x = (side_w + side_rule + split_offset + 16.0 + col * TERM_CHAR_WIDTH_PX)
                    .min(win_w - 40.0);
                let y = (term_top + row * TERM_LINE_HEIGHT_PX).min(win_h - 36.0);
                (x, y)
            }
            FocusRegion::FindBar => {
                let avail_h = (win_h - TOP_BAR_H - STATUS_BAR_H).max(0.0);
                let term_h = self.terminal_layout.height(avail_h);
                (
                    side_w + side_rule + 24.0,
                    (win_h - STATUS_BAR_H - term_h - FIND_BAR_H).max(80.0),
                )
            }
            FocusRegion::ProjectSearch => (20.0, 96.0),
            FocusRegion::Explorer | FocusRegion::Modal => (side_w + side_rule + 24.0, 120.0),
        }
    }
}

impl EntityInputHandler for RioWorkspace {
    fn text_for_range(
        &mut self,
        _range: std::ops::Range<usize>,
        _adjusted_range: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        Some(self.ime_marked.clone().unwrap_or_default())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let len = self
            .ime_marked
            .as_ref()
            .map(|s| s.encode_utf16().count())
            .unwrap_or(0);
        Some(UTF16Selection {
            range: len..len,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        self.ime_marked
            .as_ref()
            .map(|s| 0..s.encode_utf16().count())
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.ime_marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ime_marked = None;
        self.commit_text_input(text);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<std::ops::Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ime_marked = if new_text.is_empty() {
            None
        } else {
            Some(new_text.to_string())
        };
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (x, y) = self.ime_anchor_xy();
        Some(Bounds::new(
            point(px(x), px(y)),
            size(px(2.0), px(LINE_HEIGHT_PX)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
