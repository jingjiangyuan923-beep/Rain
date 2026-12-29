//! Unified 36px custom titlebar: app badge, compact menus, project switcher pill,
//! layout toggles, and Win11 Fluent caption controls (`—` / `□` / `×`).

#![cfg(feature = "ui")]

use crate::core::layout::TerminalMode;
use crate::core::theme::colors;
#[cfg(windows)]
use crate::platform::{
    is_cursor_over_win11_window, is_win11_maximized, request_win11_close, toggle_win11_maximize,
};
use crate::ui::icons::{icon, rio_badge_image, Icon};
use crate::ui::state::{FocusRegion, ModalKind, PopupMenu, TOP_BAR_H};
use crate::ui::widgets::tooltip_view;
use crate::ui::workspace::RioWorkspace;
use gpui::{
    div, img, prelude::*, px, rgb, Context, FontWeight, MouseButton, SharedString, Window,
    WindowControlArea,
};
#[cfg(windows)]
use raw_window_handle::RawWindowHandle;

impl RioWorkspace {
    pub(super) fn render_top_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let project_label = self
            .project_root
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("打开文件夹")
            .to_string();

        let side_open = !self.active_sidebar_layout().collapsed;
        let term_open = self.terminal_layout.mode != TerminalMode::Hidden;

        #[cfg(windows)]
        let is_maximized = match self.window_handle {
            Some(RawWindowHandle::Win32(h)) => is_win11_maximized(h.hwnd.get()),
            _ => window.is_maximized(),
        };
        #[cfg(not(windows))]
        let is_maximized = window.is_maximized();

        #[cfg(windows)]
        let win_hovered = window.is_window_hovered()
            || matches!(
                self.window_handle,
                Some(RawWindowHandle::Win32(h)) if is_cursor_over_win11_window(h.hwnd.get())
            );
        #[cfg(not(windows))]
        let win_hovered = window.is_window_hovered();

        let menu_base_x: f32 = if cfg!(target_os = "macos") {
            82.0
        } else {
            36.0
        };

        // Left: Rio mini squircle badge (Win11) + compact menus + native drag spacer
        let mut left_cluster = div().flex().flex_row().items_center().h_full().flex_1();

        if cfg!(target_os = "macos") {
            left_cluster = left_cluster.pl(px(76.0));
        } else {
            left_cluster = left_cluster.child(
                div()
                    .id("top-rio-badge")
                    .flex()
                    .items_center()
                    .justify_center()
                    .pl(px(10.0))
                    .pr(px(6.0))
                    .h_full()
                    .cursor_pointer()
                    .tooltip(tooltip_view("关于 Rio"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.open_modal(ModalKind::About, false, window, cx);
                            cx.notify();
                        }),
                    )
                    .child(img(rio_badge_image()).size(px(18.0)).rounded(px(4.0))),
            );
        }

        let mut menu_strip = div().flex().flex_row().items_center().gap(px(1.0));
        for (idx, name) in ["文件", "编辑", "查找", "显示", "终端"]
            .into_iter()
            .enumerate()
        {
            let active =
                matches!(self.popup_menu, Some(PopupMenu::TopMenu { name: n, .. }) if n == name);
            let menu_x = menu_base_x + idx as f32 * 40.0;
            menu_strip = menu_strip.child(
                div()
                    .id(("top-menu", idx))
                    .flex()
                    .items_center()
                    .h(px(24.0))
                    .px(px(7.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .bg(if active {
                        rgb(colors::SELECTED)
                    } else {
                        rgb(colors::BAR)
                    })
                    .hover(move |s| {
                        if active {
                            s.bg(rgb(colors::SELECTED))
                        } else {
                            s.bg(rgb(colors::RAISED))
                        }
                    })
                    .text_size(px(12.5))
                    .text_color(rgb(if active { colors::FG } else { colors::MUTED }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if matches!(this.popup_menu, Some(PopupMenu::TopMenu { name: n, .. }) if n == name)
                            {
                                this.close_popups();
                            } else {
                                this.open_popup(PopupMenu::TopMenu { name, x: menu_x }, window, cx);
                            }
                            cx.notify();
                        }),
                    )
                    .child(name),
            );
        }

        left_cluster = left_cluster.child(menu_strip).child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        );

        // Center: sleek project switcher pill
        let center_folder = div()
            .id("top-project-pill")
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .px(px(10.0))
            .h(px(24.0))
            .rounded(px(6.0))
            .bg(rgb(0x22252b))
            .border_1()
            .border_color(rgb(0x2c3038))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0x2a2e36)).border_color(rgb(0x393e48)))
            .tooltip(tooltip_view("切换项目文件夹 (Ctrl+O)"))
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(colors::FG))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.pick_folder_dialog(false, cx);
                }),
            )
            .child(icon(Icon::Folder, 13.5, colors::ACCENT))
            .child(SharedString::from(project_label))
            .child(icon(Icon::ChevronDown, 10.5, colors::DIM));

        // Right: drag spacer + layout toggles + Win11 caption controls
        let mut right_cluster = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .h_full()
            .flex_1()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(3.0))
                    .pr(px(if cfg!(windows) { 4.0 } else { 10.0 }))
                    .child(
                        div()
                            .id("top-btn-search")
                            .w(px(26.0))
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if self.showing_search && side_open {
                                rgb(0x252d3a)
                            } else {
                                rgb(colors::BAR)
                            })
                            .hover(|s| s.bg(rgb(colors::RAISED)))
                            .tooltip(tooltip_view("项目查找 (Ctrl+Shift+F)"))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close_popups();
                                    if this.showing_search && !this.search_layout.collapsed {
                                        this.showing_search = false;
                                        this.focus_region = FocusRegion::Explorer;
                                    } else {
                                        this.open_project_search(false);
                                    }
                                    this.reclaim_focus(window, cx);
                                    this.sync_preview_for_active_doc();
                                    cx.notify();
                                }),
                            )
                            .child(icon(
                                Icon::Search,
                                13.5,
                                if self.showing_search && side_open {
                                    colors::ACCENT
                                } else {
                                    colors::MUTED
                                },
                            )),
                    )
                    .child(
                        div()
                            .id("top-btn-sidebar")
                            .w(px(26.0))
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if side_open && !self.showing_search {
                                rgb(0x252d3a)
                            } else {
                                rgb(colors::BAR)
                            })
                            .hover(|s| s.bg(rgb(colors::RAISED)))
                            .tooltip(tooltip_view("切换侧边栏 (Ctrl+B)"))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close_popups();
                                    if this.showing_search {
                                        this.showing_search = false;
                                    } else {
                                        let mut l = this.active_sidebar_layout();
                                        l.collapsed = !l.collapsed;
                                        this.set_active_sidebar_layout(l);
                                    }
                                    this.reclaim_focus(window, cx);
                                    this.sync_preview_for_active_doc();
                                    this.sync_terminal_sizes();
                                    cx.notify();
                                }),
                            )
                            .child(icon(
                                Icon::PanelLeft,
                                14.5,
                                if side_open && !self.showing_search {
                                    colors::ACCENT
                                } else {
                                    colors::MUTED
                                },
                            )),
                    )
                    .child(
                        div()
                            .id("top-btn-terminal")
                            .w(px(26.0))
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if term_open {
                                rgb(0x252d3a)
                            } else {
                                rgb(colors::BAR)
                            })
                            .hover(|s| s.bg(rgb(colors::RAISED)))
                            .tooltip(tooltip_view("切换终端面板 (Ctrl+J)"))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close_popups();
                                    this.terminal_layout.mode =
                                        if this.terminal_layout.mode == TerminalMode::Hidden {
                                            TerminalMode::Split
                                        } else {
                                            TerminalMode::Hidden
                                        };
                                    if this.terminal_layout.mode != TerminalMode::Hidden {
                                        this.focus_region = FocusRegion::Terminal;
                                    } else {
                                        this.focus_region = FocusRegion::Editor;
                                    }
                                    this.reclaim_focus(window, cx);
                                    this.sync_preview_for_active_doc();
                                    this.sync_terminal_sizes();
                                    cx.notify();
                                }),
                            )
                            .child(icon(
                                Icon::PanelBottom,
                                14.5,
                                if term_open {
                                    colors::ACCENT
                                } else {
                                    colors::MUTED
                                },
                            )),
                    ),
            );

        if cfg!(windows) {
            right_cluster = right_cluster
                .child(
                    div()
                        .w(px(1.0))
                        .h(px(14.0))
                        .mx(px(4.0))
                        .bg(rgb(colors::BORDER)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .h_full()
                        .child(
                            div()
                                .id("win-min")
                                .w(px(46.0))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(move |s| if win_hovered { s.bg(rgb(0x2f3540)) } else { s })
                                .window_control_area(WindowControlArea::Min)
                                .on_click(cx.listener(|_this, _, window, cx| {
                                    cx.stop_propagation();
                                    window.minimize_window();
                                }))
                                .child(icon(Icon::WinMinimize, 11.0, colors::SECONDARY_TEXT)),
                        )
                        .child(
                            div()
                                .id("win-max")
                                .w(px(46.0))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(move |s| if win_hovered { s.bg(rgb(0x2f3540)) } else { s })
                                .window_control_area(WindowControlArea::Max)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    let _ = this;
                                    #[cfg(windows)]
                                    if let Some(RawWindowHandle::Win32(h)) = this.window_handle {
                                        toggle_win11_maximize(h.hwnd.get());
                                        return;
                                    }
                                    window.zoom_window();
                                }))
                                .child(icon(
                                    if is_maximized {
                                        Icon::WinRestore
                                    } else {
                                        Icon::WinMaximize
                                    },
                                    11.0,
                                    colors::SECONDARY_TEXT,
                                )),
                        )
                        .child(
                            div()
                                .id("win-close")
                                .w(px(46.0))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(move |s| if win_hovered { s.bg(rgb(0xc42b1c)) } else { s })
                                .window_control_area(WindowControlArea::Close)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    let _ = this;
                                    #[cfg(windows)]
                                    if let Some(RawWindowHandle::Win32(h)) = this.window_handle {
                                        request_win11_close(h.hwnd.get());
                                        return;
                                    }
                                    window.remove_window();
                                }))
                                .child(icon(Icon::WinClose, 11.0, colors::FG)),
                        ),
                );
        }

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(TOP_BAR_H))
            .w_full()
            .bg(rgb(colors::BAR))
            .border_b_1()
            .border_color(rgb(colors::BORDER))
            .child(left_cluster)
            .child(center_folder)
            .child(right_cluster)
    }
}
