//! Integrated multi-tab & nested split Terminal Console lifecycle and rendering.

#![cfg(feature = "ui")]

use crate::core::console_layout::{Axis, Rect};
use crate::core::editor_geometry;
use crate::core::layout::TerminalMode;
use crate::core::path_util::shell_drop_text;
use crate::core::scroll::{scroll_terminal_lines, ScrollSurface};
use crate::core::theme::{colors, font_size, radius, space};
use crate::terminal::env::{ShellChoice, ShellLaunchSpec};
use crate::terminal::mouse::{encode_mouse, MouseButtonCode, MouseMods, MouseReport};
use crate::terminal::selection::{GridPoint, TermSelection};
use crate::terminal::session::TerminalSession;
use crate::terminal::view::TERM_LINE_HEIGHT_PX;
use crate::ui::icons::{icon, Icon};
use crate::ui::state::{DragKind, FocusRegion, ModalKind, PopupMenu, TOP_BAR_H};
use crate::ui::terminal_grid_view::{GridProps, TerminalGridView};
use crate::ui::widgets::icon_action_btn;
use crate::ui::workspace::geometry::{SPLITTER_W, STATUS_BAR_H};
use crate::ui::workspace::{gpui_wheel_delta, RioWorkspace};
use gpui::StyleRefinement;
use gpui::{
    div, prelude::*, px, rgb, ClipboardItem, Context, Div, ExternalPaths, Modifiers, MouseButton,
    MouseDownEvent, ScrollEvent, SharedString, Stateful,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const HEADER_H: f32 = 31.;

impl RioWorkspace {
    /// Blink phase for the focused terminal cursor; steady cursors are always on.
    pub(super) fn terminal_cursor_on(
        &self,
        snap: &crate::terminal::session::TerminalSnapshot,
    ) -> bool {
        !snap.cursor_blinking
            || crate::core::theme::cursor_blink_on(self.cursor_blink_epoch.elapsed())
    }

    fn blinking_cursor_shown(&self) -> bool {
        self.focus_region == FocusRegion::Terminal
            && self
                .console_layout
                .current()
                .and_then(|id| self.term_snapshots.get(id))
                .is_some_and(|s| s.cursor_visible && s.cursor_blinking)
    }

    /// How long the pump may sleep before a blinking cursor must be redrawn.
    pub(super) fn cursor_blink_wait(&self) -> Option<Duration> {
        self.blinking_cursor_shown()
            .then(|| crate::core::theme::time_to_next_blink_flip(self.cursor_blink_epoch.elapsed()))
    }

    /// Returns `true` when the blink phase flipped since the last frame.
    pub(super) fn poll_cursor_blink(&mut self) -> bool {
        let on = !self.blinking_cursor_shown()
            || crate::core::theme::cursor_blink_on(self.cursor_blink_epoch.elapsed());
        std::mem::replace(&mut self.blink_phase, on) != on
    }

    pub(super) fn terminal_bounds(&self) -> Rect {
        let side = self.sidebar_width();
        let left = if side > 0. { side + SPLITTER_W } else { 0. };
        let height = self
            .terminal_layout
            .height((self.window_size.1 - TOP_BAR_H - STATUS_BAR_H).max(0.));
        let header = if self.terminal_layout.mode == TerminalMode::Split {
            HEADER_H
        } else {
            0.
        };
        Rect {
            x: left,
            y: self.window_size.1 - STATUS_BAR_H - height + header,
            w: (self.window_size.0 - left).max(0.),
            h: (height - header).max(0.),
        }
    }

    pub(super) fn pane_bounds(&self) -> Rect {
        let r = self.terminal_bounds();
        let width = self.side_width();
        Rect::size(
            if width > 0. {
                r.w - width - SPLITTER_W
            } else {
                r.w
            },
            r.h,
        )
    }

    pub(super) fn reveal_terminal_tab(&self) {
        if let Some(i) = self
            .console_layout
            .tabs()
            .position(|id| Some(&id) == self.console_layout.current())
        {
            self.terminal_scroll.scroll_to_item(i);
        }
    }

    /// Closes the panel once its last session is gone.
    pub(super) fn hide_terminal_if_empty(&mut self) {
        if self.console_layout.current().is_some()
            || self.terminal_layout.mode == TerminalMode::Hidden
        {
            return;
        }
        self.terminal_layout.mode = TerminalMode::Hidden;
        if self.focus_region == FocusRegion::Terminal {
            self.focus_region = FocusRegion::Editor;
        }
        self.sync_preview_for_active_doc();
    }

    pub(super) fn toggle_maximized(&mut self) {
        self.terminal_layout.mode = if self.terminal_layout.mode == TerminalMode::Expanded {
            TerminalMode::Split
        } else {
            TerminalMode::Expanded
        };
        self.focus_region = FocusRegion::Terminal;
        self.reveal_terminal_tab();
        self.sync_preview_for_active_doc();
        self.sync_terminal_sizes();
    }

    pub(super) fn zoom_terminal(&mut self) {
        if !self.console_layout.is_split() {
            self.toggle_maximized();
            return;
        }
        if self.terminal_layout.mode == TerminalMode::Hidden {
            self.terminal_layout.mode = TerminalMode::Split;
        }
        self.console_layout.toggle_zoom();
        self.focus_region = FocusRegion::Terminal;
        self.sync_preview_for_active_doc();
        self.sync_terminal_sizes();
    }

    pub(super) fn set_default_shell(&mut self, choice: ShellChoice) {
        self.default_shell = choice;
        self.prefs.default_shell = choice.as_pref().to_string();
        self.prefs.save();
        self.show_toast(format!("已将默认终端设为 {}", choice.display_label()));
    }

    pub(super) fn spawn_terminal(&mut self, choice: Option<ShellChoice>) {
        let cwd = self
            .project_root
            .clone()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        self.start_session(
            cwd,
            ShellLaunchSpec::discover_for(choice.unwrap_or(self.default_shell)),
            None,
        );
    }

    pub(super) fn split_terminal(&mut self, axis: Axis) {
        if self.console_layout.current().is_none() {
            self.spawn_terminal(None);
        }
        if let Some(t) = self
            .console_layout
            .current()
            .and_then(|id| self.terminals.get(id))
        {
            self.start_session(t.current_directory(), t.launch.clone(), Some(axis));
        }
    }

    fn start_session(&mut self, cwd: PathBuf, spec: ShellLaunchSpec, split: Option<Axis>) {
        let id = self.next_term_id;
        // Place the pane first so the shell starts at its real size instead of being resized
        // (and redrawing its prompt) right after launch.
        let previous_mode = self.terminal_layout.mode;
        if previous_mode == TerminalMode::Hidden {
            self.terminal_layout.mode = TerminalMode::Split;
        }
        if let Some(axis) = split {
            self.console_layout.split(id, axis);
        } else {
            self.console_layout.append(id);
        }
        let advance = self.glyphs.terminal_advance;
        let (cols, rows) = self
            .console_layout
            .geometry(self.pane_bounds())
            .pane(id)
            .filter(|r| r.w > 0. && r.h > 0.)
            .map_or((100, 18), |r| {
                editor_geometry::terminal_grid_size(r.w, r.h, advance)
            });
        match TerminalSession::spawn(
            id,
            self.next_term_number,
            cwd,
            Some(spec),
            cols,
            rows,
            self.wake.clone(),
        ) {
            Ok(mut session) => {
                self.next_term_id += 1;
                self.next_term_number += 1;
                self.term_snapshots
                    .insert(id, std::sync::Arc::new(session.snapshot()));
                self.terminals.insert(id, session);
                if split.is_none() {
                    self.reveal_terminal_tab();
                }
                self.focus_region = FocusRegion::Terminal;
                self.sync_preview_for_active_doc();
                self.sync_terminal_sizes();
            }
            Err(err) => {
                self.console_layout.remove(id);
                self.terminal_layout.mode = previous_mode;
                self.show_toast(format!("启动终端失败：{err}"));
            }
        }
    }

    /// Cell under window point `(x, y)` in terminal `id`, clamped to its grid.
    pub(in crate::ui) fn terminal_cell_under(&self, id: u64, x: f32, y: f32) -> Option<GridPoint> {
        let snap = self.term_snapshots.get(&id)?;
        let pane = self.console_layout.geometry(self.pane_bounds()).pane(id)?;
        let bounds = self.terminal_bounds();
        let (col, row) = editor_geometry::terminal_cell_at(
            x - bounds.x - pane.x,
            y - bounds.y - pane.y,
            self.glyphs.terminal_advance,
        );
        Some(GridPoint {
            row: row.min(snap.rows.saturating_sub(1)),
            col: col.min(snap.cols.saturating_sub(1)),
        })
    }

    /// Sends `report` when the app in terminal `id` tracks the mouse; returns whether it does.
    fn report_terminal_mouse(
        &mut self,
        id: u64,
        report: MouseReport,
        cell: GridPoint,
        modifiers: &Modifiers,
    ) -> bool {
        let Some((tracking, drag, sgr)) = self
            .term_snapshots
            .get(&id)
            .map(|s| (s.mouse_mode, s.mouse_drag, s.mouse_sgr))
        else {
            return false;
        };
        if !tracking {
            return false;
        }
        if matches!(report, MouseReport::Drag(_)) && !drag {
            return true;
        }
        let mods = MouseMods {
            shift: modifiers.shift,
            alt: modifiers.alt,
            ctrl: modifiers.control,
        };
        if let Some(bytes) = encode_mouse(report, cell.col, cell.row, mods, sgr) {
            if let Some(term) = self.terminals.get_mut(&id) {
                term.write_input(&bytes);
            }
        }
        true
    }

    /// Left press in a terminal pane: forwarded to mouse-tracking apps, otherwise starts a
    /// selection. Shift bypasses tracking so text can still be selected inside TUI apps.
    fn terminal_mouse_down(&mut self, id: u64, ev: &MouseDownEvent) {
        let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
        let Some(cell) = self.terminal_cell_under(id, x, y) else {
            return;
        };
        let press = MouseReport::Press(MouseButtonCode::Left);
        if !ev.modifiers.shift && self.report_terminal_mouse(id, press, cell, &ev.modifiers) {
            self.term_mouse_button = Some((id, MouseButtonCode::Left));
            self.term_selection = None;
            return;
        }
        self.term_selection = Some((id, TermSelection::at(cell)));
        self.term_selecting = Some(id);
    }

    /// Pointer motion while a terminal selection or TUI button press is active.
    /// Returns `true` when the view changed.
    pub(in crate::ui) fn terminal_mouse_move(
        &mut self,
        x: f32,
        y: f32,
        left_held: bool,
        modifiers: &Modifiers,
    ) -> bool {
        if !left_held {
            // A release outside the window never reaches `on_mouse_up`.
            return self.terminal_mouse_up(x, y, modifiers);
        }
        if let Some((id, button)) = self.term_mouse_button {
            if let Some(cell) = self.terminal_cell_under(id, x, y) {
                self.report_terminal_mouse(id, MouseReport::Drag(button), cell, modifiers);
            }
            return false;
        }
        let Some(id) = self.term_selecting else {
            return false;
        };
        let Some(cell) = self.terminal_cell_under(id, x, y) else {
            return false;
        };
        match &mut self.term_selection {
            Some((sid, sel)) if *sid == id && sel.head != cell => {
                sel.head = cell;
                true
            }
            _ => false,
        }
    }

    /// Ends a terminal selection drag or TUI press. Returns `true` when the view changed.
    pub(in crate::ui) fn terminal_mouse_up(
        &mut self,
        x: f32,
        y: f32,
        modifiers: &Modifiers,
    ) -> bool {
        if let Some((id, button)) = self.term_mouse_button.take() {
            if let Some(cell) = self.terminal_cell_under(id, x, y) {
                self.report_terminal_mouse(id, MouseReport::Release(button), cell, modifiers);
            }
        }
        if self.term_selecting.take().is_some()
            && self.term_selection.is_some_and(|(_, s)| s.is_empty())
        {
            self.term_selection = None;
            return true;
        }
        false
    }

    /// Copies the selection of terminal `tid`, or its visible output when nothing is selected.
    pub(in crate::ui) fn copy_terminal_output(&mut self, tid: u64, cx: &mut Context<Self>) {
        let selected = self
            .term_selection
            .filter(|(id, sel)| *id == tid && !sel.is_empty())
            .and_then(|(_, sel)| self.term_snapshots.get(&tid).map(|s| sel.text(&s.lines)))
            .filter(|text| !text.is_empty());
        let (text, toast) = match selected {
            Some(text) => (text, "已复制选中内容"),
            None => (
                self.terminals
                    .get(&tid)
                    .map(|t| t.copy_visible_text())
                    .unwrap_or_default(),
                "已复制终端可见输出",
            ),
        };
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.marked_copied_path = None;
            self.show_toast(toast);
        }
    }

    /// Creates, drops and refreshes the cached grid view of every terminal. Only views whose
    /// props changed are notified; unchanged grids are reused from the previous frame.
    pub(in crate::ui) fn sync_term_views(&mut self, cx: &mut Context<Self>) {
        self.term_views
            .retain(|id, _| self.terminals.contains_key(id));
        let current = self.console_layout.current().copied();
        let terminal_focused = self.focus_region == FocusRegion::Terminal;
        let advance = self.glyphs.terminal_advance;
        let ids: Vec<u64> = self.terminals.keys().copied().collect();
        for id in ids {
            let snapshot = self.term_snapshots.get(&id).cloned();
            let props = GridProps {
                cursor_on: snapshot.as_ref().is_none_or(|s| self.terminal_cursor_on(s)),
                focused: terminal_focused && current == Some(id),
                advance,
                selection: self
                    .term_selection
                    .filter(|(sid, _)| *sid == id)
                    .map(|(_, sel)| sel),
                snapshot,
            };
            let view = self
                .term_views
                .entry(id)
                .or_insert_with(|| cx.new(|_| TerminalGridView::default()))
                .clone();
            view.update(cx, |grid, cx| {
                if grid.set_props(props) {
                    cx.notify();
                }
            });
        }
    }

    /// Whether terminal `tid` has a non-empty selection.
    pub(in crate::ui) fn has_terminal_selection(&self, tid: u64) -> bool {
        self.term_selection
            .is_some_and(|(id, sel)| id == tid && !sel.is_empty())
    }

    pub(super) fn close_terminal(&mut self, id: u64, force: bool) {
        self.close_terminals(vec![id], force);
    }

    pub(super) fn close_terminal_tab(&mut self, id: u64) {
        self.close_terminals(self.console_layout.members(id), false);
    }

    pub(super) fn close_terminals(&mut self, ids: Vec<u64>, force: bool) {
        if !force
            && ids.iter().any(|id| {
                self.terminals
                    .get(id)
                    .is_some_and(TerminalSession::has_running_task)
            })
        {
            self.popup_menu = None;
            if self.focus_region != FocusRegion::Modal {
                self.pre_modal_focus = Some(self.focus_region);
            }
            self.modal = Some(ModalKind::ConfirmCloseTerminal { ids });
            self.modal_select_all = false;
            self.focus_region = FocusRegion::Modal;
            self.sync_preview_for_active_doc();
            return;
        }
        for id in ids {
            if let Some(mut term) = self.terminals.remove(&id) {
                term.terminate();
            }
            self.term_snapshots.remove(&id);
            self.console_layout.remove(id);
        }
        self.hide_terminal_if_empty();
        self.reveal_terminal_tab();
        self.sync_terminal_sizes();
    }

    pub(super) fn insert_paths_into_active_terminal(&mut self, paths: &[PathBuf]) {
        let Some(&term_id) = self.console_layout.current() else {
            return;
        };
        let Some(term) = self.terminals.get_mut(&term_id) else {
            return;
        };
        let strings: Vec<String> = paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        if let Some(escaped) = shell_drop_text(&strings, term.shell_kind) {
            term.paste_text(&escaped);
            self.focus_region = FocusRegion::Terminal;
        }
    }

    pub(super) fn sync_terminal_sizes(&mut self) {
        if self.dragging.is_some() && self.last_term_resize_at.elapsed() < Duration::from_millis(60)
        {
            self.term_resize_deferred = true;
            return;
        }
        self.term_resize_deferred = false;
        self.last_term_resize_at = Instant::now();

        let bounds = self.pane_bounds();
        if bounds.h <= 0. {
            return;
        }
        let advance = self.glyphs.terminal_advance;
        for (id, r) in self.console_layout.geometry(bounds).panes {
            let (cols, rows) = editor_geometry::terminal_grid_size(r.w, r.h, advance);
            if let Some(term) = self.terminals.get_mut(&id) {
                if term.last_size() != (cols, rows) {
                    term.resize(cols, rows);
                    self.term_selection = None;
                }
            }
        }
    }

    fn render_terminal_tab(
        &self,
        id: u64,
        is_current: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let title = self
            .console_layout
            .name(id)
            .map(str::to_owned)
            .or_else(|| self.terminals.get(&id).map(|t| t.display_title()))
            .unwrap_or_else(|| format!("Shell {id}"));
        let term_focused = self.focus_region == FocusRegion::Terminal;

        div()
            .id(("term-tab", id as usize))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::SM))
            .h(px(24.0))
            .flex_shrink_0()
            .max_w(px(180.0))
            .px(px(space::MD))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .bg(if is_current {
                rgb(colors::RAISED)
            } else {
                rgb(colors::BAR)
            })
            .hover(|s| s.bg(rgb(colors::RAISED)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    if ev.click_count >= 2 {
                        let cur = this
                            .console_layout
                            .name(id)
                            .map(str::to_owned)
                            .unwrap_or_default();
                        this.open_modal(
                            ModalKind::RenameTerminal {
                                term_id: id,
                                input: cur,
                            },
                            true,
                            window,
                            cx,
                        );
                    } else {
                        this.console_layout.select(id);
                        this.focus_region = FocusRegion::Terminal;
                        this.sync_terminal_sizes();
                    }
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.close_terminal_tab(id);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_popup(
                        PopupMenu::TerminalTabContext {
                            term_id: id,
                            x: f32::from(ev.position.x),
                            y: f32::from(ev.position.y),
                        },
                        window,
                        cx,
                    );
                    cx.notify();
                }),
            )
            .child(icon(
                Icon::Terminal,
                13.0,
                if is_current && term_focused {
                    colors::ACCENT
                } else if is_current {
                    colors::FG
                } else {
                    colors::DIM
                },
            ))
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(font_size::TAB))
                    .text_color(rgb(if is_current {
                        colors::FG
                    } else {
                        colors::MUTED
                    }))
                    .child(SharedString::from(title)),
            )
            .child(
                div()
                    .id(("term-tab-close", id as usize))
                    .flex_shrink_0()
                    .w(px(16.0))
                    .h(px(16.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::SM))
                    .hover(|s| s.bg(rgb(colors::SELECTED)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.close_terminal_tab(id);
                            cx.notify();
                        }),
                    )
                    .child(icon(Icon::Close, 10.5, colors::MUTED)),
            )
    }

    fn render_terminal_pane(&self, term_id: u64, cx: &mut Context<Self>) -> Stateful<Div> {
        let pane_body = match self.term_views.get(&term_id) {
            Some(view) => div()
                .flex_1()
                .size_full()
                .child(view.clone().cached(StyleRefinement::default().size_full())),
            None => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .bg(rgb(colors::CONSOLE))
                .text_color(rgb(colors::DIM))
                .child("正在启动终端…"),
        };

        div()
            .id(("term-pane", term_id as usize))
            .on_click(
                cx.listener(move |this, event, _, cx| this.preview_at_click(term_id, event, cx)),
            )
            .drag_over::<PathBuf>(|s, _, _, _| s.border_1().border_color(rgb(colors::ACCENT)))
            .drag_over::<ExternalPaths>(|s, _, _, _| s.border_1().border_color(rgb(colors::ACCENT)))
            .on_drop(cx.listener(move |this, path: &PathBuf, window, cx| {
                this.reclaim_focus(window, cx);
                this.console_layout.select(term_id);
                this.insert_paths_into_active_terminal(std::slice::from_ref(path));
                cx.notify();
            }))
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.console_layout.select(term_id);
                    this.focus_region = FocusRegion::Terminal;
                    this.terminal_mouse_down(term_id, ev);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.console_layout.select(term_id);
                    this.focus_region = FocusRegion::Terminal;
                    this.open_popup(
                        PopupMenu::TerminalBodyContext {
                            term_id,
                            x: f32::from(ev.position.x),
                            y: f32::from(ev.position.y),
                        },
                        window,
                        cx,
                    );
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                let rows = scroll_terminal_lines(gpui_wheel_delta(ev.delta), TERM_LINE_HEIGHT_PX);
                let lines = this.wheel.rows(ScrollSurface::Terminal(term_id), rows) as i32;
                if lines == 0 {
                    return;
                }
                let cell = this
                    .terminal_cell_under(
                        term_id,
                        f32::from(ev.position.x),
                        f32::from(ev.position.y),
                    )
                    .unwrap_or(GridPoint { row: 0, col: 0 });
                let report = if lines > 0 {
                    MouseReport::WheelUp
                } else {
                    MouseReport::WheelDown
                };
                if this.report_terminal_mouse(term_id, report, cell, &ev.modifiers) {
                    for _ in 1..lines.unsigned_abs().clamp(1, 5) {
                        this.report_terminal_mouse(term_id, report, cell, &ev.modifiers);
                    }
                } else if let Some(term) = this.terminals.get_mut(&term_id) {
                    term.scroll_lines(lines);
                    let snap = term.snapshot();
                    this.term_snapshots
                        .insert(term_id, std::sync::Arc::new(snap));
                    this.term_selection = None;
                }
                cx.notify();
            }))
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, window, cx| {
                this.reclaim_focus(window, cx);
                this.console_layout.select(term_id);
                this.insert_paths_into_active_terminal(paths.paths());
                cx.notify();
            }))
            .child(pane_body)
    }

    pub(super) fn render_terminal_header(&self, cx: &mut Context<Self>) -> Div {
        let expanded = self.terminal_layout.mode == TerminalMode::Expanded;
        let split = self.console_layout.is_split();
        let mut strip = div()
            .id("terminal-strip")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::XS))
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .px(px(space::SM))
            .overflow_x_scroll()
            .track_scroll(&self.terminal_scroll);
        if !expanded {
            strip = strip.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, _| {
                    this.begin_drag(DragKind::Terminal, ev.position.y.into());
                }),
            );
        }
        for id in self.console_layout.tabs() {
            strip = strip.child(self.render_terminal_tab(
                id,
                Some(&id) == self.console_layout.current(),
                cx,
            ));
        }
        let mut controls = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::XS))
            .pr(px(space::SM))
            .flex_shrink_0()
            .child(icon_action_btn(
                "term-new",
                Icon::Plus,
                13.5,
                colors::MUTED,
                false,
                "新建终端 (Ctrl+T)",
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.spawn_terminal(None);
                    cx.notify();
                }),
            ));
        for (id, icon, axis, label) in [
            (
                "term-right",
                Icon::SplitHorizontal,
                Axis::Right,
                "向右分屏 (Ctrl+Shift+D)",
            ),
            (
                "term-down",
                Icon::SplitVertical,
                Axis::Down,
                "向下分屏 (Ctrl+Shift+E)",
            ),
        ] {
            controls = controls.child(icon_action_btn(
                id,
                icon,
                14.,
                colors::MUTED,
                false,
                label,
                cx.listener(move |this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.split_terminal(axis);
                    cx.notify();
                }),
            ));
        }
        if split {
            controls = controls.child(icon_action_btn(
                "term-expand",
                if expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronUp
                },
                13.,
                colors::MUTED,
                false,
                "最大化或还原终端 (Ctrl+Shift+J)",
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.toggle_maximized();
                    cx.notify();
                }),
            ));
        }
        div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(HEADER_H))
            .min_w(px(0.))
            .bg(rgb(colors::BAR))
            .when(expanded, |bar| bar.flex_1())
            .when(!expanded, |bar| {
                bar.w_full()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(colors::BORDER))
            })
            .child(strip)
            .child(controls)
    }

    pub(super) fn render_terminal_console(&self, height: f32, cx: &mut Context<Self>) -> Div {
        let mut console = div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(height))
            .flex_shrink_0()
            .bg(rgb(colors::CONSOLE));
        if self.terminal_layout.mode != TerminalMode::Expanded {
            console = console.child(self.render_terminal_header(cx));
        }
        let bounds = self.pane_bounds();
        let layout = self.console_layout.geometry(bounds);
        let mut body = div().relative().flex().flex_1().w_full().overflow_hidden();
        if layout.panes.is_empty() {
            body = body.items_center().justify_center().child(
                div()
                    .id("term-empty-new")
                    .cursor_pointer()
                    .text_color(rgb(colors::ACCENT))
                    .child("＋ 新建终端")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.reclaim_focus(window, cx);
                            this.spawn_terminal(None);
                            cx.notify();
                        }),
                    ),
            );
        }
        let multiple = layout.panes.len() > 1;
        for (id, r) in layout.panes {
            let current = self.console_layout.current() == Some(&id);
            let pane = div()
                .absolute()
                .flex()
                .left(px(r.x))
                .top(px(r.y))
                .w(px(r.w))
                .h(px(r.h))
                .overflow_hidden()
                .child(self.render_terminal_pane(id, cx))
                .when(multiple && current, |p| {
                    p.child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .left(px(2.))
                            .w(px(2.))
                            .h(px(20.))
                            .bg(rgb(colors::ACCENT)),
                    )
                });
            body = body.child(pane);
        }
        for d in layout.dividers {
            let r = d.rect;
            let vertical = d.axis == Axis::Right;
            let handle = div()
                .absolute()
                .flex()
                .items_center()
                .justify_center()
                .left(px(r.x))
                .top(px(r.y))
                .w(px(r.w))
                .h(px(r.h))
                .when(vertical, |s| s.cursor_col_resize())
                .when(!vertical, |s| s.cursor_row_resize())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        if ev.click_count >= 2 {
                            this.console_layout.resize(d.key, 0.5);
                            this.sync_terminal_sizes();
                            cx.notify();
                        } else {
                            this.begin_drag(
                                DragKind::TerminalSplit(d),
                                if vertical {
                                    ev.position.x.into()
                                } else {
                                    ev.position.y.into()
                                },
                            );
                        }
                    }),
                )
                .child(
                    div()
                        .bg(rgb(colors::BORDER))
                        .when(vertical, |s| s.w(px(1.)).h_full())
                        .when(!vertical, |s| s.h(px(1.)).w_full()),
                );
            body = body.child(handle);
        }
        console.child(self.render_side_preview(body, cx))
    }
}
