//! One cached GPUI view per terminal grid. PTY output and cursor blink notify only this view, so
//! the workspace (editor, sidebar, tabs, status bar) is not re-rendered for every terminal frame.

#![cfg(feature = "ui")]

use crate::core::theme::colors;
use crate::terminal::selection::TermSelection;
use crate::terminal::session::TerminalSnapshot;
use crate::terminal::view::render_terminal_grid;
use gpui::{div, prelude::*, rgb, Context, IntoElement, Render, Window};
use std::sync::Arc;

/// Everything a grid draws. The workspace pushes fresh props after each pump pass and render.
#[derive(Clone, Default)]
pub struct GridProps {
    pub snapshot: Option<Arc<TerminalSnapshot>>,
    pub focused: bool,
    pub cursor_on: bool,
    pub advance: f32,
    pub selection: Option<TermSelection>,
}

impl GridProps {
    /// Snapshots are compared by identity: a new `Arc` means new terminal content.
    fn same_as(&self, other: &Self) -> bool {
        let same_snapshot = match (&self.snapshot, &other.snapshot) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same_snapshot
            && self.focused == other.focused
            && self.cursor_on == other.cursor_on
            && self.advance == other.advance
            && self.selection == other.selection
    }
}

#[derive(Default)]
pub struct TerminalGridView {
    props: GridProps,
}

impl TerminalGridView {
    /// Replaces the props; returns whether the grid has to repaint.
    pub fn set_props(&mut self, props: GridProps) -> bool {
        if self.props.same_as(&props) {
            return false;
        }
        self.props = props;
        true
    }
}

impl Render for TerminalGridView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let props = &self.props;
        match &props.snapshot {
            Some(snap) => render_terminal_grid(
                snap,
                props.focused,
                props.cursor_on,
                props.advance,
                props.selection,
            ),
            None => div()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .bg(rgb(colors::CONSOLE))
                .text_color(rgb(colors::DIM))
                .child("正在启动终端…"),
        }
    }
}
