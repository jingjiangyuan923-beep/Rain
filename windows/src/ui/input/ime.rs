//! Windows 11 TSF / macOS IME composition and candidate window positioning (`EntityInputHandler`).

use crate::core::editor_geometry;
use crate::editor::view::LINE_HEIGHT_PX;
use crate::terminal::view::{TERM_LINE_HEIGHT_PX, TERM_PAD_X, TERM_PAD_Y};
use crate::ui::state::{FocusRegion, ModalKind, TOP_BAR_H};
use crate::ui::workspace::geometry::{
    BREADCRUMB_H, FIND_BAR_H, SPLITTER_W, STATUS_BAR_H, TAB_STRIP_H,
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
                self.cursor_blink_epoch = std::time::Instant::now();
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
                    self.request_find_refresh();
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
        let side_w = self.sidebar_width();
        let side_rule = if side_w > 0.0 { SPLITTER_W } else { 0.0 };
        if self.modal.is_some() {
            return ((win_w - 380.0) * 0.5 + 20.0, win_h * 0.5);
        }
        match self.focus_region {
            FocusRegion::Editor => {
                let active = self.store.active_id;
                let buf = self.store.active().and_then(|d| d.text_buffer());
                let (line_1, visual_col) = buf
                    .map(|b| (b.cursor_line_col().0, b.cursor_visual_col()))
                    .unwrap_or((1, 0));
                let total_lines = buf.map(|b| b.len_lines()).unwrap_or(1);
                let scroll = active
                    .and_then(|id| self.editor_scroll_lines.get(&id).copied())
                    .unwrap_or(0);
                let scroll_x = active
                    .and_then(|id| self.editor_scroll_x.get(&id).copied())
                    .unwrap_or(0.0);
                let vis_row = line_1.saturating_sub(1).saturating_sub(scroll) as f32;
                let origin = editor_geometry::code_origin_x(side_w, self.doc_gutter_w(total_lines));
                let caret = editor_geometry::visual_col_x(visual_col, self.glyphs.code_advance);
                let x = (origin + caret - scroll_x).max(origin).min(win_w - 40.0);
                let y = (TOP_BAR_H + TAB_STRIP_H + BREADCRUMB_H + vis_row * LINE_HEIGHT_PX)
                    .min(win_h - 60.0);
                (x, y)
            }
            FocusRegion::Terminal => {
                let bounds = self.terminal_bounds();
                let pane = self
                    .console_layout
                    .current()
                    .and_then(|id| self.console_layout.geometry(self.pane_bounds()).pane(*id))
                    .unwrap_or_default();
                let (col, row) = self
                    .console_layout
                    .current()
                    .and_then(|id| self.term_snapshots.get(id))
                    .map(|s| (s.cursor_col as f32, s.cursor_row as f32))
                    .unwrap_or((0.0, 0.0));
                let x = (bounds.x + pane.x + TERM_PAD_X + col * self.glyphs.terminal_advance)
                    .min(win_w - 40.0);
                let y =
                    (bounds.y + pane.y + TERM_PAD_Y + row * TERM_LINE_HEIGHT_PX).min(win_h - 36.0);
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
