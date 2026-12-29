//! Left sidebar views: Explorer directory tree (`explorer`) and Project Search / Replace (`search`).

#![cfg(feature = "ui")]

mod explorer;
mod search;

use crate::ui::state::TOP_BAR_H;
use crate::ui::workspace::geometry::STATUS_BAR_H;
use crate::ui::workspace::RioWorkspace;
use gpui::{prelude::*, Context};
use std::path::{Path, PathBuf};

/// Explorer header bar height (logical px).
pub(super) const SIDEBAR_HEADER_H: f32 = 34.0;
/// Single Explorer row height (logical px).
pub(super) const EXPLORER_ROW_H: f32 = 28.0;
/// Single Project Search hit row height (logical px).
pub(super) const SEARCH_HIT_ROW_H: f32 = 44.0;

impl RioWorkspace {
    pub(in crate::ui) fn render_sidebar(
        &self,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.showing_search {
            self.render_project_search_sidebar(width, cx)
                .into_any_element()
        } else {
            self.render_explorer_sidebar(width, cx).into_any_element()
        }
    }

    pub(in crate::ui) fn selected_parent_dir(&self) -> Option<PathBuf> {
        let sel = self.tree.selected.as_ref()?;
        if sel.is_dir() {
            Some(sel.clone())
        } else {
            sel.parent().map(Path::to_path_buf)
        }
    }

    /// Number of whole directory rows that fit inside the Explorer list viewport.
    /// Shared by rendering, mouse wheel clamping, and keyboard `Up`/`Down`/`PageUp`/`PageDown`.
    pub(in crate::ui) fn explorer_visible_rows(&self) -> usize {
        let list_h =
            (self.window_size.1 - TOP_BAR_H - SIDEBAR_HEADER_H - STATUS_BAR_H - 8.0).max(0.0);
        ((list_h / EXPLORER_ROW_H).floor() as usize).max(6)
    }

    /// Ensures `row_idx` lies inside the visible Explorer viewport window.
    pub(in crate::ui) fn ensure_explorer_row_visible(&mut self, row_idx: usize, total_rows: usize) {
        let vis = self.explorer_visible_rows();
        let max_scroll = total_rows.saturating_sub(vis);
        if row_idx < self.explorer_scroll {
            self.explorer_scroll = row_idx.min(max_scroll);
        } else if row_idx >= self.explorer_scroll + vis {
            self.explorer_scroll = row_idx
                .saturating_sub(vis.saturating_sub(1))
                .min(max_scroll);
        }
    }
}
