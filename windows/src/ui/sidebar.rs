//! Left sidebar views: Explorer directory tree (with drag-import & scrollbar thumb)
//! and Project Search/Replace panel.

#![cfg(feature = "ui")]

use crate::core::files::copy_into;
use crate::core::path_util::platform_path_key;
use crate::core::theme::{colors, file_style, font_size};
use crate::services::BgMessage;
use crate::ui::icons::{icon, Icon};
use crate::ui::state::{FocusRegion, ModalKind, PopupMenu, TOP_BAR_H};
use crate::ui::widgets::{mini_action_btn, tooltip_view, vertical_scrollbar_thumb};
use crate::ui::workspace::RioWorkspace;
use gpui::{
    div, prelude::*, px, rgb, Context, ExternalPaths, FontWeight, MouseButton, MouseDownEvent,
    ScrollDelta, ScrollEvent, SharedString,
};
use std::path::{Path, PathBuf};
use std::thread;

impl RioWorkspace {
    pub(super) fn render_sidebar(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        if self.showing_search {
            self.render_project_search_sidebar(width, cx).into_any_element()
        } else {
            self.render_explorer_sidebar(width, cx).into_any_element()
        }
    }

    pub(super) fn selected_parent_dir(&self) -> Option<PathBuf> {
        let sel = self.tree.selected.as_ref()?;
        if sel.is_dir() {
            Some(sel.clone())
        } else {
            sel.parent().map(Path::to_path_buf)
        }
    }

    fn render_explorer_sidebar(&self, width: f32, cx: &mut Context<Self>) -> gpui::Div {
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

        let visible_cap =
            (((self.window_size.1 - TOP_BAR_H - 34.0 - 27.0) / 28.0).ceil() as usize + 2).max(12);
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
                let delta = match ev.delta {
                    ScrollDelta::Lines(p) => -(p.y * 3.0).round() as isize,
                    ScrollDelta::Pixels(p) => -(f32::from(p.y) / 28.0).round() as isize,
                };
                let max_scroll = total_rows.saturating_sub(visible_cap.saturating_sub(2)) as isize;
                this.explorer_scroll =
                    (this.explorer_scroll as isize + delta).clamp(0, max_scroll.max(0)) as usize;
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
            for (vis_idx, row) in rows.iter().skip(start_row).take(visible_cap).enumerate() {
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
                let ctx_path = row_path.clone();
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
                    .h(px(28.0))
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
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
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
                                let focus_ed = ev.click_count >= 2;
                                this.open_file(click_path.clone(), focus_ed);
                            }
                            cx.notify();
                        }),
                    )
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

            let vis_fit = visible_cap.saturating_sub(2).max(1);
            if total_rows > vis_fit {
                let track_h = (self.window_size.1 - TOP_BAR_H - 34.0 - 27.0 - 8.0).max(40.0);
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
                    .tree
                    .selected
                    .as_ref()
                    .map(|p| {
                        if p.is_dir() {
                            p.clone()
                        } else {
                            p.parent().unwrap_or(p).to_path_buf()
                        }
                    })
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
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(34.0))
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
                                                this.open_popup(
                                                    PopupMenu::ExplorerCreate {
                                                        parent: root.clone(),
                                                        x: f32::from(ev.position.x) - 10.0,
                                                        y: TOP_BAR_H + 34.0,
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
                    ),
            )
            .child(list)
    }

    fn render_project_search_sidebar(&self, width: f32, cx: &mut Context<Self>) -> gpui::Div {
        let total_hits = self.search_svc.results.hits.len();
        let visible_cap = (((self.window_size.1 - 240.0) / 44.0).ceil() as usize + 2).max(10);
        let start_hit = self.search_svc.scroll.min(total_hits.saturating_sub(1));

        let mut results_box = div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .py(px(4.0))
            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                let delta = match ev.delta {
                    ScrollDelta::Lines(p) => -(p.y * 3.0).round() as isize,
                    ScrollDelta::Pixels(p) => -(f32::from(p.y) / 44.0).round() as isize,
                };
                let max_scroll = total_hits.saturating_sub(visible_cap.saturating_sub(2)) as isize;
                this.search_svc.scroll =
                    (this.search_svc.scroll as isize + delta).clamp(0, max_scroll.max(0)) as usize;
                cx.notify();
            }));

        for (vis_idx, hit) in self
            .search_svc
            .results
            .hits
            .iter()
            .skip(start_hit)
            .take(visible_cap)
            .enumerate()
        {
            let hit_idx = start_hit + vis_idx;
            let h = hit.clone();
            let filename = hit
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            results_box = results_box.child(
                div()
                    .id(("search-hit", hit_idx))
                    .flex()
                    .flex_col()
                    .px(px(10.0))
                    .py(px(5.0))
                    .mx(px(4.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(colors::RAISED)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.open_file(h.path.clone(), true);
                            if let Some(doc_id) = this.store.active_id {
                                if let Some(doc) =
                                    this.store.documents.iter_mut().find(|d| d.id == doc_id)
                                {
                                    let _ = doc.ensure_text_loaded();
                                    doc.showing_preview = false;
                                    if let Some(buf) = doc.text_buffer_mut() {
                                        buf.select_range(h.byte_range.clone());
                                    }
                                }
                                this.teardown_webview();
                                this.center_cursor_in_viewport(doc_id);
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .text_size(px(12.0))
                            .child(
                                div()
                                    .text_color(rgb(colors::ACCENT))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(filename),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .text_color(rgb(colors::DIM))
                                            .child(format!(":{}", hit.line)),
                                    )
                                    .child({
                                        let single = vec![hit.clone()];
                                        mini_action_btn(
                                            ("search-hit-repl", hit_idx),
                                            "替换",
                                            cx.listener(move |this, _, window, cx| {
                                                cx.stop_propagation();
                                                let repl = this.search_svc.replacement.clone();
                                                this.open_modal(
                                                    ModalKind::ConfirmReplaceAll {
                                                        hits: single.clone(),
                                                        replacement: repl,
                                                    },
                                                    false,
                                                    window,
                                                    cx,
                                                );
                                                cx.notify();
                                            }),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(colors::SECONDARY_TEXT))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(SharedString::from(hit.snippet.clone())),
                    ),
            );
        }

        let summary = if self.search_svc.running {
            "正在搜索…".to_string()
        } else if self.search_svc.query.is_empty() {
            "输入关键词后实时搜索项目".to_string()
        } else {
            format!(
                "{} 处匹配 · {} 个文件",
                self.search_svc.results.hits.len(),
                self.search_svc.results.files
            )
        };

        let query_focused =
            self.focus_region == FocusRegion::ProjectSearch && !self.search_svc.focus_replace;
        let repl_focused =
            self.focus_region == FocusRegion::ProjectSearch && self.search_svc.focus_replace;

        div()
            .flex()
            .flex_col()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(colors::SIDE))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(34.0))
                    .px(px(12.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(colors::MUTED))
                            .child(if self.search_svc.focus_replace {
                                "项目替换"
                            } else {
                                "项目查找"
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .id("search-btn-refresh")
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(5.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(rgb(colors::RAISED)))
                                    .tooltip(tooltip_view("重新搜索"))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.reclaim_focus(window, cx);
                                            this.trigger_project_search();
                                            cx.notify();
                                        }),
                                    )
                                    .child(icon(Icon::Refresh, 13.0, colors::MUTED)),
                            )
                            .child(
                                div()
                                    .id("search-btn-close")
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(5.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(rgb(colors::RAISED)))
                                    .tooltip(tooltip_view("关闭项目查找"))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.showing_search = false;
                                            this.focus_region = FocusRegion::Explorer;
                                            this.reclaim_focus(window, cx);
                                            this.sync_preview_for_active_doc();
                                            cx.notify();
                                        }),
                                    )
                                    .child(icon(Icon::Close, 12.5, colors::MUTED)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .p(px(10.0))
                    .border_b_1()
                    .border_color(rgb(colors::BORDER))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .px(px(8.0))
                            .py(px(5.0))
                            .rounded(px(4.0))
                            .bg(rgb(colors::BG))
                            .border_1()
                            .border_color(if query_focused {
                                rgb(colors::ACCENT)
                            } else {
                                rgb(colors::BORDER)
                            })
                            .text_size(px(13.0))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.close_popups();
                                    this.reclaim_focus(window, cx);
                                    this.focus_region = FocusRegion::ProjectSearch;
                                    this.search_svc.focus_replace = false;
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .text_color(rgb(if self.search_svc.query.is_empty() {
                                        colors::DIM
                                    } else {
                                        colors::FG
                                    }))
                                    .child(if self.search_svc.query.is_empty() {
                                        SharedString::from("查找内容…")
                                    } else {
                                        SharedString::from(self.search_svc.query.clone())
                                    }),
                            )
                            .when(query_focused, |d| {
                                d.child(
                                    div()
                                        .w(px(1.5))
                                        .h(px(14.0))
                                        .ml(px(1.0))
                                        .bg(rgb(colors::ACCENT)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .px(px(8.0))
                            .py(px(5.0))
                            .rounded(px(4.0))
                            .bg(rgb(colors::BG))
                            .border_1()
                            .border_color(if repl_focused {
                                rgb(colors::ACCENT)
                            } else {
                                rgb(colors::BORDER)
                            })
                            .text_size(px(13.0))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.close_popups();
                                    this.reclaim_focus(window, cx);
                                    this.focus_region = FocusRegion::ProjectSearch;
                                    this.search_svc.focus_replace = true;
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .text_color(rgb(if self.search_svc.replacement.is_empty() {
                                        colors::DIM
                                    } else {
                                        colors::FG
                                    }))
                                    .child(if self.search_svc.replacement.is_empty() {
                                        SharedString::from("替换为…（留空则删除匹配）")
                                    } else {
                                        SharedString::from(self.search_svc.replacement.clone())
                                    }),
                            )
                            .when(repl_focused, |d| {
                                d.child(
                                    div()
                                        .w(px(1.5))
                                        .h(px(14.0))
                                        .ml(px(1.0))
                                        .bg(rgb(colors::ACCENT)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(mini_action_btn(
                                "search-case-btn",
                                if self.search_svc.case_sensitive {
                                    "Aa ✓"
                                } else {
                                    "Aa"
                                },
                                cx.listener(|this, _, _, cx| {
                                    this.search_svc.case_sensitive =
                                        !this.search_svc.case_sensitive;
                                    this.search_svc.scroll = 0;
                                    this.trigger_project_search();
                                    cx.notify();
                                }),
                            ))
                            .child(mini_action_btn(
                                "search-replace-all",
                                "全部替换",
                                cx.listener(|this, _, window, cx| {
                                    if !this.search_svc.running
                                        && !this.search_svc.results.hits.is_empty()
                                    {
                                        this.open_modal(
                                            ModalKind::ConfirmReplaceAll {
                                                hits: this.search_svc.results.hits.clone(),
                                                replacement: this.search_svc.replacement.clone(),
                                            },
                                            false,
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    }
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgb(colors::DIM))
                            .child(summary),
                    ),
            )
            .child(results_box)
    }
}
