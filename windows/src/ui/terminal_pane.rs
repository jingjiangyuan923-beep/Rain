//! Integrated multi-tab & left/right split Terminal Console lifecycle and rendering.

#![cfg(feature = "ui")]

use crate::core::layout::TerminalMode;
use crate::core::path_util::shell_drop_text;
use crate::core::scroll::scroll_terminal_lines;
use crate::core::theme::{colors, font_size};
use crate::terminal::env::{ShellChoice, ShellLaunchSpec};
use crate::terminal::session::TerminalSession;
use crate::terminal::view::{render_terminal_grid, TERM_CHAR_WIDTH_PX, TERM_LINE_HEIGHT_PX};
use crate::ui::icons::{icon, Icon};
use crate::ui::state::{DragKind, FocusRegion, ModalKind, PopupMenu, TOP_BAR_H};
use crate::ui::widgets::icon_action_btn;
use crate::ui::workspace::{gpui_wheel_delta, RioWorkspace};
use gpui::{
    div, prelude::*, px, rgb, Context, Div, ExternalPaths, MouseButton, MouseDownEvent,
    ScrollEvent, SharedString, Stateful,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

impl RioWorkspace {
    pub(super) fn terminal_split_x(&self, right_w: f32) -> f32 {
        self.terminal_split_x_for(right_w * self.terminal_split_ratio, right_w)
    }

    pub(super) fn terminal_split_x_for(&self, desired_x: f32, right_w: f32) -> f32 {
        let left_min = 220.0_f32.min(right_w * 0.5);
        let right_min = 250.0_f32.min(right_w * 0.5);
        desired_x
            .clamp(left_min, (right_w - right_min).max(left_min))
            .round()
    }

    pub(super) fn set_default_shell(&mut self, choice: ShellChoice) {
        self.default_shell = choice;
        self.prefs.default_shell = choice.as_pref().to_string();
        self.prefs.save();
        self.show_toast(format!("已将默认终端设为 {}", choice.display_label()));
    }

    pub(super) fn spawn_terminal(&mut self, choice: Option<ShellChoice>) -> u64 {
        let id = self.next_term_id;
        self.next_term_id += 1;
        let number = self.next_term_number;
        self.next_term_number += 1;

        let cwd = self
            .project_root
            .clone()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let spec = Some(ShellLaunchSpec::discover_for(
            choice.unwrap_or(self.default_shell),
        ));

        match TerminalSession::spawn(id, number, cwd, spec, 100, 18) {
            Ok(mut session) => {
                let snap = session.snapshot();
                self.terminals.insert(id, session);
                self.term_snapshots.insert(id, snap);
                self.console_layout.append(id);
                if self.terminal_layout.mode == TerminalMode::Hidden {
                    self.terminal_layout.mode = TerminalMode::Split;
                }
            }
            Err(err) => {
                self.show_toast(format!("启动终端失败：{err}"));
            }
        }
        id
    }

    pub(super) fn toggle_terminal_split(&mut self) {
        if self.terminal_layout.mode == TerminalMode::Hidden {
            self.terminal_layout.mode = TerminalMode::Split;
        }
        let mut created_ids = Vec::new();
        let mut next_id = self.next_term_id;
        let mut next_num = self.next_term_number;
        let cwd = self
            .project_root
            .clone()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));

        let need_spawn = !self.console_layout.is_split() && self.console_layout.items().len() < 2;
        if need_spawn {
            let needed = 2 - self.console_layout.items().len();
            for _ in 0..needed {
                let id = next_id;
                let num = next_num;
                let spec = Some(ShellLaunchSpec::discover_for(self.default_shell));
                match TerminalSession::spawn(id, num, cwd.clone(), spec, 80, 18) {
                    Ok(mut session) => {
                        next_id += 1;
                        next_num += 1;
                        let snap = session.snapshot();
                        created_ids.push((id, session, snap));
                    }
                    Err(err) => {
                        self.show_toast(format!("启动分屏终端失败：{err}"));
                        return;
                    }
                }
            }
        }
        self.next_term_id = next_id;
        self.next_term_number = next_num;
        let mut pre_ids = created_ids
            .iter()
            .map(|(id, _, _)| *id)
            .collect::<Vec<_>>()
            .into_iter();
        for (id, session, snap) in created_ids {
            self.terminals.insert(id, session);
            self.term_snapshots.insert(id, snap);
        }

        self.console_layout
            .toggle_split(|| pre_ids.next().unwrap_or(0));
        self.sync_preview_for_active_doc();
        self.sync_terminal_sizes();
    }

    pub(super) fn close_terminal(&mut self, id: u64, force: bool) {
        if !force {
            if let Some(term) = self.terminals.get(&id) {
                if term.has_running_task() {
                    self.popup_menu = None;
                    if self.focus_region != FocusRegion::Modal {
                        self.pre_modal_focus = Some(self.focus_region);
                    }
                    self.modal = Some(ModalKind::ConfirmCloseTerminal { term_id: id });
                    self.modal_select_all = false;
                    self.focus_region = FocusRegion::Modal;
                    self.sync_preview_for_active_doc();
                    return;
                }
            }
        }
        if let Some(mut term) = self.terminals.remove(&id) {
            term.terminate();
        }
        self.term_snapshots.remove(&id);
        self.console_layout.remove(&id);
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

        let (win_w, win_h) = self.window_size;
        let side_w = self.active_sidebar_layout().width((win_w - 530.0).max(0.0));
        let right_w = (win_w - side_w - if side_w > 0.0 { 5.0 } else { 0.0 }).max(200.0);
        let avail_h = (win_h - TOP_BAR_H - 27.0).max(0.0);
        let term_h = self.terminal_layout.height(avail_h);
        if term_h <= 40.0 {
            return;
        }
        let body_h = (term_h - 32.0 - 12.0).max(TERM_LINE_HEIGHT_PX);
        let rows = (body_h / TERM_LINE_HEIGHT_PX).floor().max(4.0) as u16;

        let targets: Vec<(u64, f32)> = if let Some(split) = self.console_layout.split() {
            let split_x = self.terminal_split_x(right_w);
            let left_w = (split_x - 24.0).max(120.0);
            let right_pane_w = (right_w - split_x - 25.0).max(120.0);
            vec![(split.left, left_w), (split.right, right_pane_w)]
        } else {
            self.console_layout
                .current()
                .copied()
                .map(|id| (id, (right_w - 22.0).max(120.0)))
                .into_iter()
                .collect()
        };

        for (id, pane_w) in targets {
            let cols = (pane_w / TERM_CHAR_WIDTH_PX).floor().max(20.0) as u16;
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
        selected_in_strip: bool,
        is_current: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let title = self
            .terminals
            .get(&id)
            .map(|t| t.display_title())
            .unwrap_or_else(|| format!("Shell {id}"));
        let term_focused = self.focus_region == FocusRegion::Terminal;

        div()
            .id(("term-tab", id as usize))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .h(px(24.0))
            .max_w(px(180.0))
            .px(px(8.0))
            .rounded(px(5.0))
            .cursor_pointer()
            .bg(if selected_in_strip {
                rgb(colors::RAISED)
            } else {
                rgb(colors::BAR)
            })
            .hover(|s| s.bg(rgb(colors::RAISED)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    if ev.click_count >= 2 {
                        let cur = this
                            .terminals
                            .get(&id)
                            .and_then(|t| t.custom_name.clone())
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
                        this.console_layout.select(Some(id));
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
                    this.close_terminal(id, false);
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
                } else if selected_in_strip {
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
                    } else if selected_in_strip {
                        colors::SECONDARY_TEXT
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
                            this.close_terminal(id, false);
                            cx.notify();
                        }),
                    )
                    .child(icon(Icon::Close, 10.5, colors::MUTED)),
            )
    }

    fn render_terminal_pane(&self, term_id: u64, is_focused: bool, cx: &mut Context<Self>) -> Div {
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
                    this.console_layout.focus_visible(&term_id);
                    this.console_layout.select(Some(term_id));
                    this.focus_region = FocusRegion::Terminal;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.console_layout.focus_visible(&term_id);
                    this.console_layout.select(Some(term_id));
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
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                this.console_layout.select(Some(term_id));
                this.insert_paths_into_active_terminal(paths.paths());
                cx.notify();
            }))
            .child(pane_body)
    }

    pub(super) fn render_terminal_console(&self, height: f32, cx: &mut Context<Self>) -> Div {
        let current_id = self.console_layout.current().copied();
        let split_state = self.console_layout.split().cloned();
        let is_split = split_state.is_some();
        let term_focused = self.focus_region == FocusRegion::Terminal;

        let side_w = self
            .active_sidebar_layout()
            .width((self.window_size.0 - 530.0).max(0.0));
        let right_w =
            (self.window_size.0 - side_w - if side_w > 0.0 { 5.0 } else { 0.0 }).max(200.0);
        let split_x = self.terminal_split_x(right_w);

        let controls = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(3.0))
            .pr(px(8.0))
            .flex_shrink_0()
            .child(icon_action_btn(
                "term-ctrl-new",
                Icon::Plus,
                13.5,
                colors::MUTED,
                false,
                "新建终端 (Ctrl+T)",
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.spawn_terminal(None);
                    this.focus_region = FocusRegion::Terminal;
                    this.sync_terminal_sizes();
                    cx.notify();
                }),
            ))
            .child(icon_action_btn(
                "term-ctrl-split",
                Icon::SplitHorizontal,
                14.0,
                if is_split {
                    colors::ACCENT
                } else {
                    colors::MUTED
                },
                is_split,
                if is_split {
                    "取消左右分屏 (Ctrl+Shift+D)"
                } else {
                    "左右分屏终端 (Ctrl+Shift+D)"
                },
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.toggle_terminal_split();
                    this.focus_region = FocusRegion::Terminal;
                    cx.notify();
                }),
            ))
            .child(icon_action_btn(
                "term-ctrl-expand",
                if self.terminal_layout.mode == TerminalMode::Expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronUp
                },
                13.0,
                colors::MUTED,
                false,
                if self.terminal_layout.mode == TerminalMode::Expanded {
                    "还原终端高度 (Ctrl+Shift+J)"
                } else {
                    "最大化终端 (Ctrl+Shift+J)"
                },
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.terminal_layout.mode =
                        if this.terminal_layout.mode == TerminalMode::Expanded {
                            TerminalMode::Split
                        } else {
                            TerminalMode::Expanded
                        };
                    this.sync_preview_for_active_doc();
                    this.sync_terminal_sizes();
                    cx.notify();
                }),
            ))
            .child(icon_action_btn(
                "term-ctrl-hide",
                Icon::Close,
                12.0,
                colors::MUTED,
                false,
                "隐藏终端面板 (Ctrl+J)",
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.terminal_layout.mode = TerminalMode::Hidden;
                    this.focus_region = FocusRegion::Editor;
                    this.sync_preview_for_active_doc();
                    cx.notify();
                }),
            ));

        let (header, focus_rule, panes) = if let Some(split) = split_state {
            let mut left_strip = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .w(px(split_x))
                .h_full()
                .px(px(6.0))
                .flex_shrink_0()
                .overflow_hidden();
            for &id in &split.left_items {
                left_strip = left_strip.child(self.render_terminal_tab(
                    id,
                    split.left == id,
                    current_id == Some(id),
                    cx,
                ));
            }

            let mut right_strip = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .flex_1()
                .h_full()
                .px(px(6.0))
                .overflow_hidden();
            for &id in &split.right_items {
                right_strip = right_strip.child(self.render_terminal_tab(
                    id,
                    split.right == id,
                    current_id == Some(id),
                    cx,
                ));
            }

            let header = div()
                .flex()
                .flex_row()
                .items_center()
                .h(px(30.0))
                .w_full()
                .bg(rgb(colors::BAR))
                .child(left_strip)
                .child(
                    div()
                        .w(px(1.0))
                        .h_full()
                        .flex_shrink_0()
                        .bg(rgb(colors::BORDER)),
                )
                .child(right_strip)
                .child(controls);

            let left_active = current_id == Some(split.left);
            let focus_rule = div()
                .flex()
                .flex_row()
                .items_start()
                .h(px(2.0))
                .w_full()
                .bg(rgb(colors::CONSOLE))
                .child(
                    div()
                        .w(px(split_x))
                        .flex_shrink_0()
                        .h(px(if left_active && term_focused {
                            2.0
                        } else {
                            1.0
                        }))
                        .bg(rgb(if left_active && term_focused {
                            colors::ACCENT
                        } else {
                            colors::BORDER
                        })),
                )
                .child(
                    div()
                        .w(px(1.0))
                        .h_full()
                        .flex_shrink_0()
                        .bg(rgb(colors::BORDER)),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(if !left_active && term_focused {
                            2.0
                        } else {
                            1.0
                        }))
                        .bg(rgb(if !left_active && term_focused {
                            colors::ACCENT
                        } else {
                            colors::BORDER
                        })),
                );

            let left_pane_w = (split_x - 2.0).max(120.0);
            let split_handle = div()
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .w(px(5.0))
                .h_full()
                .flex_shrink_0()
                .bg(rgb(colors::CONSOLE))
                .cursor_col_resize()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _, _| {
                        this.begin_drag(DragKind::TerminalSplit, f32::from(ev.position.x));
                    }),
                )
                .child(div().w(px(1.0)).h_full().bg(rgb(colors::BORDER)));

            let panes = div()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(left_pane_w))
                        .h_full()
                        .flex_shrink_0()
                        .overflow_hidden()
                        .child(self.render_terminal_pane(
                            split.left,
                            term_focused && left_active,
                            cx,
                        )),
                )
                .child(split_handle)
                .child(self.render_terminal_pane(split.right, term_focused && !left_active, cx));

            (header, focus_rule, panes)
        } else {
            let mut single_strip = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .flex_1()
                .h_full()
                .px(px(6.0))
                .overflow_hidden();
            for &id in self.console_layout.items() {
                let is_cur = current_id == Some(id);
                single_strip = single_strip.child(self.render_terminal_tab(id, is_cur, is_cur, cx));
            }

            let header = div()
                .flex()
                .flex_row()
                .items_center()
                .h(px(30.0))
                .w_full()
                .bg(rgb(colors::BAR))
                .child(single_strip)
                .child(controls);

            let focus_rule = div().h(px(1.0)).w_full().bg(rgb(colors::BORDER));

            let panes = if let Some(term_id) = current_id {
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(self.render_terminal_pane(term_id, term_focused, cx))
            } else {
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .bg(rgb(colors::CONSOLE))
                    .child(
                        div()
                            .id("term-empty-new")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .px(px(14.0))
                            .py(px(7.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .bg(rgb(colors::RAISED))
                            .hover(|s| s.bg(rgb(colors::SELECTED)))
                            .text_size(px(font_size::UI))
                            .text_color(rgb(colors::FG))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.reclaim_focus(window, cx);
                                    this.spawn_terminal(None);
                                    this.focus_region = FocusRegion::Terminal;
                                    this.sync_terminal_sizes();
                                    cx.notify();
                                }),
                            )
                            .child(icon(Icon::Plus, 14.0, colors::ACCENT))
                            .child("新建终端"),
                    )
            };

            (header, focus_rule, panes)
        };

        div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(height))
            .flex_shrink_0()
            .bg(rgb(colors::CONSOLE))
            .child(header)
            .child(focus_rule)
            .child(panes)
    }
}
