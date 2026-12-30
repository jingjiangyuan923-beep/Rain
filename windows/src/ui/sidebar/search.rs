//! Project-wide literal search and fingerprint-verified replace sidebar panel.

use super::{SEARCH_HIT_ROW_H, SIDEBAR_HEADER_H};
use crate::core::scroll::{clamp_scroll_offset, scroll_row_delta, ScrollSurface};
use crate::core::theme::{colors, radius, space};
use crate::ui::icons::{icon, Icon};
use crate::ui::state::{FocusRegion, ModalKind};
use crate::ui::widgets::{mini_action_btn, tooltip_view};
use crate::ui::workspace::{gpui_wheel_delta, RioWorkspace};
use gpui::{
    div, prelude::*, px, rgb, Context, Div, FontWeight, MouseButton, ScrollEvent, SharedString,
};

impl RioWorkspace {
    pub(super) fn render_project_search_sidebar(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let total_hits = self.search_svc.results.hits.len();
        let vis_fit = (((self.window_size.1 - 240.0) / SEARCH_HIT_ROW_H).floor() as usize).max(8);
        let render_cap = vis_fit + 2;
        let start_hit = self.search_svc.scroll.min(total_hits.saturating_sub(1));

        let mut results_box = div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .py(px(space::XS))
            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                let rows = scroll_row_delta(gpui_wheel_delta(ev.delta), SEARCH_HIT_ROW_H);
                let delta = this.wheel.rows(ScrollSurface::Search, rows);
                if delta == 0 {
                    return;
                }
                this.search_svc.scroll =
                    clamp_scroll_offset(this.search_svc.scroll, delta, total_hits, vis_fit);
                cx.notify();
            }));

        for (vis_idx, hit) in self
            .search_svc
            .results
            .hits
            .iter()
            .skip(start_hit)
            .take(render_cap)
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
                    .px(px(space::LG))
                    .py(px(space::SM))
                    .mx(px(space::XS))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(colors::RAISED)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.open_file(h.path.clone(), true);
                            if let Some(doc_id) = this.store.active_id {
                                if let Some(doc) = this.store.get_mut(doc_id) {
                                    let _ = doc.ensure_text_loaded();
                                    doc.showing_preview = false;
                                    if let Some(buf) = doc.text_buffer_mut() {
                                        buf.select_range(h.byte_range.clone());
                                    }
                                }
                                this.teardown_webview();
                                this.schedule_doc_background_tasks(doc_id);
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
                                    .gap(px(space::SM))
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
                    .h(px(SIDEBAR_HEADER_H))
                    .px(px(space::XL))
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
                            .gap(px(space::XXS))
                            .child(
                                div()
                                    .id("search-btn-refresh")
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(radius::MD))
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
                                    .rounded(px(radius::MD))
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
                    .gap(px(space::SM))
                    .p(px(space::LG))
                    .border_b_1()
                    .border_color(rgb(colors::BORDER))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .px(px(space::MD))
                            .py(px(space::SM))
                            .rounded(px(radius::SM))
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
                                        .ml(px(space::HAIR))
                                        .bg(rgb(colors::ACCENT)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .px(px(space::MD))
                            .py(px(space::SM))
                            .rounded(px(radius::SM))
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
                                        .ml(px(space::HAIR))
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
