//! Explorer sidebar: virtualized directory tree, Git status badges, drag-import and scrollbar.

use super::{EXPLORER_ROW_H, SIDEBAR_HEADER_H};
use crate::core::files::copy_into;
use crate::core::path_util::platform_path_key;
use crate::core::scroll::{clamp_scroll_offset, scroll_row_delta};
use crate::core::theme::{colors, file_style, font_size};
use crate::services::BgMessage;
use crate::ui::icons::{icon, Icon};
use crate::ui::state::{FocusRegion, PopupMenu, TOP_BAR_H};
use crate::ui::widgets::{tooltip_view, vertical_scrollbar_thumb};
use crate::ui::workspace::geometry::STATUS_BAR_H;
use crate::ui::workspace::{gpui_wheel_delta, RioWorkspace};
use gpui::{
    div, prelude::*, px, rgb, Context, Div, ExternalPaths, FontWeight, MouseButton, MouseDownEvent,
    ScrollEvent, SharedString,
};
use std::path::PathBuf;
use std::thread;

struct DraggedEntry(String);

impl gpui::Render for DraggedEntry {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(4.))
            .text_size(px(13.))
            .bg(rgb(colors::RAISED))
            .text_color(rgb(colors::FG))
            .child(self.0.clone())
    }
}

impl RioWorkspace {
    pub(super) fn render_explorer_sidebar(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let rows = self.tree.flat_rows();
        let total_rows = rows.len();
        let selected_key = self.tree.selected.as_deref().map(platform_path_key);
        let root_for_new = self.project_root.clone();
        let header_title = if self.pending_imports.is_copying() {
            if width < 178.0 {
                "复制中".to_string()
            } else {
                "正在复制…".to_string()
            }
        } else if self.tree.root_unreadable {
            if width < 178.0 {
                "不可读".to_string()
            } else {
                "无法读取目录".to_string()
            }
        } else if let Some(ref root) = self.project_root {
            root.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("资源管理器")
                .to_string()
        } else {
            "资源管理器".to_string()
        };

        let vis_fit = self.explorer_visible_rows();
        let render_cap = vis_fit + 2;
        let start_row = self.explorer_scroll.min(total_rows.saturating_sub(1));

        let mut list = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .py(px(4.0))
            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                let delta = scroll_row_delta(gpui_wheel_delta(ev.delta), EXPLORER_ROW_H);
                if delta == 0 {
                    return;
                }
                let vis = this.explorer_visible_rows();
                this.explorer_scroll =
                    clamp_scroll_offset(this.explorer_scroll, delta, total_rows, vis);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    if this.project_root.is_none() {
                        return;
                    }
                    this.focus_region = FocusRegion::Explorer;
                    this.open_popup(
                        PopupMenu::ExplorerContext {
                            target: None,
                            x: f32::from(ev.position.x),
                            y: f32::from(ev.position.y),
                        },
                        window,
                        cx,
                    );
                    cx.notify();
                }),
            );

        if self.project_root.is_none() {
            list = list.child(
                div()
                    .px(px(14.0))
                    .py(px(16.0))
                    .text_size(px(font_size::STATUS))
                    .text_color(rgb(colors::DIM))
                    .child("尚未打开文件夹，按 Ctrl+O 打开项目。"),
            );
        } else {
            for (vis_idx, row) in rows.iter().skip(start_row).take(render_cap).enumerate() {
                let row_path = row.path.clone();
                let is_selected = selected_key.as_deref() == Some(row.key.as_str());
                let change = self.git_svc.change_for_key(&row.key);
                let is_ignored = change.as_ref().map(|c| c.is_ignored()).unwrap_or(false);
                let style = file_style(&row.path);
                let indent = (row.depth.saturating_sub(1) as f32) * 14.0 + 8.0;

                let name_color = if is_ignored {
                    colors::DIM
                } else if is_selected {
                    colors::FG
                } else {
                    colors::SECONDARY_TEXT
                };

                let click_path = row_path.clone();
                let ctx_path = row_path;
                let is_folder = row.is_folder;

                let leading = if row.is_folder {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .flex_shrink_0()
                        .child(icon(
                            if row.expanded {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronRight
                            },
                            11.0,
                            if row.expanded {
                                colors::ACCENT
                            } else {
                                colors::DIM
                            },
                        ))
                        .child(icon(
                            if row.expanded {
                                Icon::FolderOpen
                            } else {
                                Icon::Folder
                            },
                            14.0,
                            if is_ignored {
                                colors::DIM
                            } else if row.expanded {
                                colors::ACCENT
                            } else {
                                0x7a89a1
                            },
                        ))
                } else {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .pl(px(14.0))
                        .flex_shrink_0()
                        .child(icon(
                            Icon::from_file_kind(style.icon),
                            14.5,
                            if is_ignored { colors::DIM } else { style.rgb },
                        ))
                };

                let mut row_el = div()
                    .id(("tree-row", start_row + vis_idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(EXPLORER_ROW_H))
                    .mx(px(6.0))
                    .pl(px(indent))
                    .pr(px(8.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if is_selected {
                        rgb(colors::SELECTED)
                    } else {
                        rgb(colors::SIDE)
                    })
                    .hover(move |s| {
                        if is_selected {
                            s.bg(rgb(colors::SELECTED))
                        } else {
                            s.bg(rgb(colors::RAISED))
                        }
                    })
                    .on_drag(click_path.clone(), |path, _, _, cx| {
                        cx.new(|_| {
                            DraggedEntry(
                                path.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned(),
                            )
                        })
                    })
                    .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, window, cx| {
                        if ev.is_right_click() || ev.is_middle_click() {
                            return;
                        }
                        this.close_popups();
                        this.tree.selected = Some(click_path.clone());
                        this.focus_region = FocusRegion::Explorer;
                        this.reclaim_focus(window, cx);
                        if is_folder {
                            let (_exp, git_dirs) = this.tree.toggle_expand(&click_path);
                            for g in git_dirs {
                                this.git_svc.discover_for(&g, &this.bg_tx);
                            }
                        } else {
                            let focus_ed = ev.click_count() >= 2;
                            this.open_file(click_path.clone(), focus_ed);
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.tree.selected = Some(ctx_path.clone());
                            this.focus_region = FocusRegion::Explorer;
                            this.open_popup(
                                PopupMenu::ExplorerContext {
                                    target: Some(ctx_path.clone()),
                                    x: f32::from(ev.position.x),
                                    y: f32::from(ev.position.y),
                                },
                                window,
                                cx,
                            );
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.0))
                            .overflow_hidden()
                            .child(leading)
                            .child(
                                div()
                                    .text_size(px(font_size::TREE))
                                    .text_color(rgb(name_color))
                                    .whitespace_nowrap()
                                    .child(SharedString::from(row.name.clone())),
                            ),
                    );

                if let Some(ref c) = change {
                    if !is_ignored {
                        if row.is_folder {
                            row_el = row_el.child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .mr(px(2.0))
                                    .rounded_full()
                                    .flex_shrink_0()
                                    .bg(rgb(c.color())),
                            );
                        } else {
                            row_el = row_el.child(
                                div()
                                    .px(px(4.5))
                                    .py(px(1.0))
                                    .rounded(px(3.5))
                                    .bg(rgb(0x23262e))
                                    .flex_shrink_0()
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(c.color()))
                                    .child(c.badge()),
                            );
                        }
                    }
                }
                list = list.child(row_el);
            }

            if total_rows > vis_fit {
                let track_h =
                    (self.window_size.1 - TOP_BAR_H - SIDEBAR_HEADER_H - STATUS_BAR_H - 8.0)
                        .max(40.0);
                list = list.child(vertical_scrollbar_thumb(
                    track_h, 4.0, vis_fit, total_rows, start_row, 4.0,
                ));
            }
        }

        div()
            .flex()
            .flex_col()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(colors::SIDE))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let target_dir = this
                    .selected_parent_dir()
                    .or_else(|| this.project_root.clone());
                if let Some(dir) = target_dir {
                    let list: Vec<PathBuf> = paths.paths().to_vec();
                    this.pending_imports.begin(list.len());
                    let tx = this.bg_tx.clone();
                    thread::spawn(move || {
                        let mut last = None;
                        for src in &list {
                            if let Ok(copied) = copy_into(src, &dir) {
                                let is_dir = copied.is_dir();
                                last = Some((copied, is_dir));
                            }
                        }
                        let _ = tx.send(BgMessage::ImportDone { dir, last });
                    });
                    cx.notify();
                }
            }))
            .child(self.render_explorer_header(header_title, root_for_new, cx))
            .child(list)
    }

    fn render_explorer_header(
        &self,
        header_title: String,
        root_for_new: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(SIDEBAR_HEADER_H))
            .px(px(12.0))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if self.tree.root_unreadable {
                        colors::WARNING
                    } else {
                        colors::MUTED
                    }))
                    .child(SharedString::from(header_title)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(2.0))
                    .flex_shrink_0()
                    .when_some(root_for_new, |d, root| {
                        d.child(
                            div()
                                .id("explorer-btn-new")
                                .w(px(24.0))
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(colors::RAISED)))
                                .tooltip(tooltip_view("新建文件或文件夹"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                        cx.stop_propagation();
                                        let parent = this
                                            .selected_parent_dir()
                                            .unwrap_or_else(|| root.clone());
                                        this.open_popup(
                                            PopupMenu::ExplorerCreate {
                                                parent,
                                                x: f32::from(ev.position.x) - 10.0,
                                                y: TOP_BAR_H + SIDEBAR_HEADER_H,
                                            },
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .child(icon(Icon::Plus, 14.0, colors::MUTED)),
                        )
                    })
                    .child(
                        div()
                            .id("explorer-btn-refresh")
                            .w(px(24.0))
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(colors::RAISED)))
                            .tooltip(tooltip_view("刷新目录与 Git 状态"))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.close_popups();
                                    this.reclaim_focus(window, cx);
                                    this.tree.refresh_expanded();
                                    this.refresh_all_git();
                                    cx.notify();
                                }),
                            )
                            .child(icon(Icon::Refresh, 13.0, colors::MUTED)),
                    ),
            )
    }
}
