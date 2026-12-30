//! Integrated multi-tab & nested split Terminal Console lifecycle and rendering.

#![cfg(feature = "ui")]

use crate::core::console_layout::{Axis, Rect};
use crate::core::layout::TerminalMode;
use crate::core::path_util::shell_drop_text;
use crate::core::scroll::scroll_terminal_lines;
use crate::core::theme::{colors, font_size};
use crate::terminal::env::{ShellChoice, ShellLaunchSpec};
use crate::terminal::session::TerminalSession;
use crate::terminal::view::{
    render_terminal_grid, TERM_CHAR_WIDTH_PX, TERM_LINE_HEIGHT_PX, TERM_PAD_X, TERM_PAD_Y,
};
use crate::ui::icons::{icon, Icon};
use crate::ui::state::{DragKind, FocusRegion, ModalKind, PopupMenu, TOP_BAR_H};
use crate::ui::widgets::icon_action_btn;
use crate::ui::workspace::geometry::{SPLITTER_W, STATUS_BAR_H};
use crate::ui::workspace::{gpui_wheel_delta, RioWorkspace};
use gpui::{
    div, prelude::*, px, rgb, Context, Div, ExternalPaths, MouseButton, MouseDownEvent,
    ScrollEvent, SharedString, Stateful,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const HEADER_H: f32 = 31.;

impl RioWorkspace {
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
        match TerminalSession::spawn(id, self.next_term_number, cwd, Some(spec), 100, 18) {
            Ok(mut session) => {
                self.next_term_id += 1;
                self.next_term_number += 1;
                self.term_snapshots.insert(id, session.snapshot());
                self.terminals.insert(id, session);
                if let Some(axis) = split {
                    self.console_layout.split(id, axis);
                } else {
                    self.console_layout.append(id);
                    self.reveal_terminal_tab();
                }
                if self.terminal_layout.mode == TerminalMode::Hidden {
                    self.terminal_layout.mode = TerminalMode::Split;
                }
                self.focus_region = FocusRegion::Terminal;
                self.sync_preview_for_active_doc();
                self.sync_terminal_sizes();
            }
            Err(err) => self.show_toast(format!("启动终端失败：{err}")),
        }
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
        for (id, r) in self.console_layout.geometry(bounds).panes {
            let cols = ((r.w - 2. * TERM_PAD_X) / TERM_CHAR_WIDTH_PX)
                .floor()
                .max(10.) as u16;
            let rows = ((r.h - 2. * TERM_PAD_Y) / TERM_LINE_HEIGHT_PX)
                .floor()
                .max(4.) as u16;
            if let Some(term) = self.terminals.get_mut(&id) {
                if term.last_size() != (cols, rows) {
                    term.resize(cols, rows);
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
            .gap(px(5.0))
            .h(px(24.0))
            .flex_shrink_0()
            .max_w(px(180.0))
            .px(px(8.0))
            .rounded(px(5.0))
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
                    .rounded(px(4.0))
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

    fn render_terminal_pane(
        &self,
        term_id: u64,
        is_focused: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let pane_body = match self.term_snapshots.get(&term_id) {
            Some(snap) => render_terminal_grid(snap, is_focused),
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
                cx.listener(move |this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.console_layout.select(term_id);
                    this.focus_region = FocusRegion::Terminal;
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
                let lines = scroll_terminal_lines(gpui_wheel_delta(ev.delta), TERM_LINE_HEIGHT_PX);
                if lines == 0 {
                    return;
                }
                let mouse_tracking = this
                    .term_snapshots
                    .get(&term_id)
                    .map(|s| s.mouse_mode)
                    .unwrap_or(false);
                if let Some(term) = this.terminals.get_mut(&term_id) {
                    if mouse_tracking {
                        let steps = lines.unsigned_abs().clamp(1, 5);
                        for _ in 0..steps {
                            term.send_mouse_wheel(lines > 0, 1, 1);
                        }
                    } else {
                        term.scroll_lines(lines);
                        let snap = term.snapshot();
                        this.term_snapshots.insert(term_id, snap);
                    }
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
        let zoom = self.console_layout.zoomed();
        let mut strip = div()
            .id("terminal-strip")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.))
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .px(px(6.))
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
            .gap(px(3.))
            .pr(px(6.))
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
        controls = controls.child(icon_action_btn(
            "term-zoom",
            if zoom || (!split && expanded) {
                Icon::WinRestore
            } else {
                Icon::WinMaximize
            },
            13.,
            colors::MUTED,
            zoom,
            if split {
                "放大或还原分屏 (Ctrl+Shift+Enter)"
            } else {
                "最大化或还原终端 (Ctrl+Shift+Enter)"
            },
            cx.listener(|this, _, window, cx| {
                this.close_popups();
                this.reclaim_focus(window, cx);
                this.zoom_terminal();
                cx.notify();
            }),
        ));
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
        controls = controls.child(icon_action_btn(
            "term-hide",
            Icon::Close,
            12.,
            colors::MUTED,
            false,
            "隐藏终端面板 (Ctrl+J)",
            cx.listener(|this, _, window, cx| {
                this.close_popups();
                this.reclaim_focus(window, cx);
                this.toggle_terminal_panel();
                cx.notify();
            }),
        ));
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
                .child(self.render_terminal_pane(
                    id,
                    current && self.focus_region == FocusRegion::Terminal,
                    cx,
                ))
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
