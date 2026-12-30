//! Root layout of a Rio window: title bar, sidebar | editor / terminal column, status bar,
//! overlays and the IME pre-edit bubble — plus the draggable splitters between panes.

use super::geometry::{MIN_EDITOR_W, SPLITTER_W};
use super::{DragState, RioWorkspace};
use crate::core::console_layout::Axis;
use crate::core::editor_geometry::{self, EditorRows, GlyphMetrics};
use crate::core::layout::TerminalMode;
use crate::core::theme::{colors, font_size, fonts, radius, space};
#[cfg(windows)]
use crate::platform::apply_win11_window_chrome;
use crate::ui::state::DragKind;
use crate::ui::state::FocusRegion;
use gpui::{
    canvas, div, prelude::*, px, rgb, Context, Div, ElementInputHandler, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Render, SharedString, Window,
};
use raw_window_handle::HasWindowHandle;
#[cfg(windows)]
use raw_window_handle::RawWindowHandle;

/// Smallest sidebar drag range and terminal drag range, so dragging stays usable in tiny windows.
const MIN_SIDEBAR_DRAG_RANGE: f32 = 155.0;
const MIN_TERMINAL_DRAG_RANGE: f32 = 100.0;

impl RioWorkspace {
    /// Captures the native window handle once and applies Win11 DWM chrome.
    fn ensure_window_handle(&mut self, window: &Window) {
        if self.win11_chrome_applied {
            return;
        }
        if let Ok(handle) = HasWindowHandle::window_handle(window) {
            let raw = handle.as_raw();
            self.window_handle = Some(raw);
            #[cfg(windows)]
            if let RawWindowHandle::Win32(h) = raw {
                apply_win11_window_chrome(h.hwnd.get());
            }
            self.win11_chrome_applied = true;
            self.sync_preview_for_active_doc();
        }
    }

    /// Tracks viewport size changes and re-lays-out native children (WebView2, ConPTY).
    fn track_viewport_size(&mut self, window: &Window) {
        let vp = window.viewport_size();
        let new_size = (f32::from(vp.width), f32::from(vp.height));
        if (new_size.0 - self.window_size.0).abs() > 0.5
            || (new_size.1 - self.window_size.1).abs() > 0.5
        {
            self.window_size = new_size;
            self.reveal_terminal_tab();
            self.sync_preview_for_active_doc();
            self.sync_terminal_sizes();
        }
    }

    pub(in crate::ui) fn sidebar_width(&self) -> f32 {
        if self.terminal_layout.mode == TerminalMode::Expanded {
            return 0.;
        }
        self.active_sidebar_layout()
            .width((self.window_size.0 - MIN_EDITOR_W).max(0.0))
    }

    /// Height available to the editor + terminal column.
    fn right_column_height(&self) -> f32 {
        editor_geometry::right_column_height(self.window_size.1)
    }

    /// Measures the code, gutter and terminal fonts once so hit testing matches the drawn text.
    fn ensure_glyph_metrics(&mut self, window: &Window) {
        if self.glyphs_measured {
            return;
        }
        self.glyphs_measured = true;
        let text_system = window.text_system();
        let mono = text_system.resolve_font(&gpui::font(fonts::MONO_FAMILY));
        let advance = |size: f32| {
            text_system
                .advance(mono, px(size), '0')
                .ok()
                .map(|s| f32::from(s.width))
        };
        let glyphs = GlyphMetrics::measured(
            advance(font_size::CODE),
            advance(font_size::GUTTER),
            advance(font_size::TERMINAL),
        );
        if glyphs != self.glyphs {
            self.glyphs = glyphs;
            self.sync_terminal_sizes();
        }
    }

    /// Height of the code viewport for the current window, terminal and find-bar state.
    pub(in crate::ui) fn editor_body_h(&self) -> f32 {
        let column = self.right_column_height();
        editor_geometry::editor_body_height(
            column,
            self.terminal_layout.height(column),
            self.find_bar.visible,
        )
    }

    /// Full and rendered row counts of the code viewport (one formula for every caller).
    pub(in crate::ui) fn editor_rows(&self) -> EditorRows {
        editor_geometry::editor_rows(self.editor_body_h())
    }

    /// Gutter width for a document with `total_lines` lines.
    pub(in crate::ui) fn doc_gutter_w(&self, total_lines: usize) -> f32 {
        editor_geometry::gutter_width(total_lines, self.glyphs.gutter_digit)
    }

    /// Applies a mouse move to the active splitter drag.
    fn update_drag(&mut self, drag: DragState, pos_x: f32, pos_y: f32) {
        match drag.kind {
            DragKind::Sidebar => {
                let avail = (self.window_size.0 - MIN_EDITOR_W).max(MIN_SIDEBAR_DRAG_RANGE);
                let next = drag.start_sidebar.dragged(pos_x, avail);
                self.set_active_sidebar_layout(next);
            }
            DragKind::Terminal => {
                let avail = self.right_column_height().max(MIN_TERMINAL_DRAG_RANGE);
                let delta = drag.start_pos - pos_y;
                self.terminal_layout = drag.start_terminal.dragged(delta, avail);
                if self.terminal_layout.mode == TerminalMode::Expanded {
                    self.focus_region = FocusRegion::Terminal;
                } else if self.terminal_layout.mode == TerminalMode::Hidden
                    && self.focus_region == FocusRegion::Terminal
                {
                    self.focus_region = FocusRegion::Editor;
                }
            }
            DragKind::Preview => {
                self.side_preview.width = Some(self.window_size.0 - pos_x - SPLITTER_W * 0.5)
            }
            DragKind::TerminalSplit(divider) => {
                let pos = if divider.axis == Axis::Right {
                    pos_x
                } else {
                    pos_y
                };
                self.console_layout
                    .resize(divider.key, divider.ratio_after_drag(pos - drag.start_pos));
            }
        }
        self.sync_preview_for_active_doc();
        self.sync_terminal_sizes();
    }

    /// Horizontal splitter above the terminal (a thin grab strip when the terminal is hidden).
    fn render_terminal_splitter(&self, cx: &mut Context<Self>) -> Option<Div> {
        let start_drag = cx.listener(|this, ev: &MouseDownEvent, _, _| {
            this.begin_drag(DragKind::Terminal, f32::from(ev.position.y));
        });
        match self.terminal_layout.mode {
            TerminalMode::Split => Some(
                div()
                    .flex()
                    .flex_col()
                    .h(px(SPLITTER_W))
                    .w_full()
                    .flex_shrink_0()
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_drag)
                    .child(div().h(px(2.0)).w_full().bg(rgb(colors::BG)))
                    .child(div().h(px(1.0)).w_full().bg(rgb(colors::BORDER)))
                    .child(div().h(px(2.0)).w_full().bg(rgb(colors::BAR))),
            ),
            TerminalMode::Hidden => Some(
                div()
                    .h(px(3.0))
                    .w_full()
                    .flex_shrink_0()
                    .bg(rgb(colors::BG))
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_drag),
            ),
            TerminalMode::Expanded => None,
        }
    }

    /// Vertical splitter between the sidebar and the editor column.
    fn render_sidebar_splitter(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_row()
            .w(px(SPLITTER_W))
            .h_full()
            .flex_shrink_0()
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, _| {
                    this.begin_drag(DragKind::Sidebar, f32::from(ev.position.x));
                }),
            )
            .child(div().w(px(2.0)).h_full().bg(rgb(colors::SIDE)))
            .child(div().w(px(1.0)).h_full().bg(rgb(colors::BORDER)))
            .child(div().w(px(2.0)).h_full().bg(rgb(colors::BG)))
    }

    /// Zero-size element that registers the workspace as the window's text input handler
    /// (TSF / IME composition and committed text).
    fn render_ime_hook(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ime_focus = self.focus_handle.clone();
        let ime_entity = cx.entity();
        canvas(
            |bounds, _window, _cx| bounds,
            move |bounds, _, window, cx| {
                window.handle_input(
                    &ime_focus,
                    ElementInputHandler::new(bounds, ime_entity.clone()),
                    cx,
                );
            },
        )
        .w(px(0.0))
        .h(px(0.0))
    }

    /// Floating IME pre-edit text anchored at the caret.
    fn render_ime_preedit(&self, preedit: &str) -> Div {
        let (ix, iy) = self.ime_anchor_xy();
        div()
            .absolute()
            .left(px(ix))
            .top(px(iy))
            .px(px(space::SM))
            .py(px(space::XXS))
            .rounded(px(radius::SM))
            .bg(rgb(colors::SELECTED))
            .border_b_1()
            .border_color(rgb(colors::ACCENT))
            .text_size(px(font_size::CODE))
            .text_color(rgb(colors::FG))
            .child(SharedString::from(preedit.to_owned()))
    }
}

impl Render for RioWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_window_handle(window);
        self.track_viewport_size(window);
        self.ensure_glyph_metrics(window);
        self.sync_term_views(cx);
        // Edits can come from many input paths; remap highlights and find matches here once.
        if let Some(doc) = self.store.active_mut() {
            doc.sync_highlight_offsets();
        }
        self.sync_find_matches();

        let side_w = self.sidebar_width();
        let term_h = self.terminal_layout.height(self.right_column_height());

        let mut right_column = div().flex().flex_col().flex_1().h_full().overflow_hidden();
        if self.terminal_layout.mode != TerminalMode::Expanded {
            right_column = right_column.child(self.render_editor_area(cx));
        }
        if let Some(splitter) = self.render_terminal_splitter(cx) {
            right_column = right_column.child(splitter);
        }
        if term_h > 0.0 {
            right_column = right_column.child(self.render_terminal_console(term_h, cx));
        }

        let mut middle = div()
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .w_full()
            .overflow_hidden();
        if side_w > 0.0 {
            middle = middle
                .child(self.render_sidebar(side_w, cx))
                .child(self.render_sidebar_splitter(cx));
        }
        middle = middle.child(right_column);
        if self.terminal_layout.mode != TerminalMode::Expanded
            && self.active_sidebar_layout().collapsed
        {
            // Leave a grab target even when the actual splitter has zero width.
            let edge = |width: f32, height: f32, cx: &mut Context<Self>| {
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .h(px(height))
                    .w(px(width))
                    .cursor_col_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.begin_drag(DragKind::Sidebar, ev.position.x.into());
                        }),
                    )
            };
            middle = middle.child(edge(
                crate::terminal::view::TERM_PAD_X,
                self.right_column_height(),
                cx,
            ));
            let editor_h = self.right_column_height() - term_h - SPLITTER_W;
            if self.store.active().is_none() && editor_h >= 48. {
                middle = middle.child(edge(24., editor_h, cx));
            }
        }

        let mut root = div()
            .relative()
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(colors::BG))
            .text_color(rgb(colors::FG))
            .font_family(fonts::UI_FAMILY)
            .child(self.render_ime_hook(cx))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.handle_key_down(ev, window, cx);
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
                if let Some(drag) = this.dragging {
                    this.update_drag(drag, x, y);
                    cx.notify();
                }
                if this.editor_selecting_doc.is_some() {
                    // A release outside the window never reaches `on_mouse_up`.
                    if ev.pressed_button != Some(MouseButton::Left) {
                        this.end_editor_drag_select();
                    } else {
                        this.editor_drag_pointer = Some((x, y));
                        if this.drag_select_to(x, y, false) {
                            cx.notify();
                        }
                    }
                }
                if (this.term_selecting.is_some() || this.term_mouse_button.is_some())
                    && this.terminal_mouse_move(
                        x,
                        y,
                        ev.pressed_button == Some(MouseButton::Left),
                        &ev.modifiers,
                    )
                {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, _, cx| {
                    let was_dragging = this.dragging.take().is_some();
                    this.end_editor_drag_select();
                    let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
                    if this.terminal_mouse_up(x, y, &ev.modifiers) {
                        cx.notify();
                    }
                    if was_dragging {
                        this.sync_preview_for_active_doc();
                    }
                    if was_dragging && this.term_resize_deferred {
                        this.sync_terminal_sizes();
                        cx.notify();
                    }
                }),
            )
            .child(self.render_top_bar(window, cx))
            .child(middle)
            .child(self.render_status_bar(cx));

        if let Some(menu) = &self.popup_menu {
            root = root.child(self.render_popup_menu(menu, cx));
        }
        if let Some(modal) = &self.modal {
            root = root.child(self.render_modal(modal, cx));
        }
        if let Some(preedit) = &self.ime_marked {
            root = root.child(self.render_ime_preedit(preedit));
        }
        root
    }
}
