//! In-file Find and Replace bar docked along the bottom of the active code editor.

use crate::core::theme::{colors, radius, space};
use crate::ui::icons::Icon;
use crate::ui::state::FocusRegion;
use crate::ui::widgets::{icon_action_btn, mini_action_btn};
use crate::ui::workspace::geometry::FIND_BAR_H;
use crate::ui::workspace::RioWorkspace;
use gpui::{div, prelude::*, px, rgb, Context, Div, MouseButton, SharedString};

impl RioWorkspace {
    pub(super) fn render_find_bar(&self, cx: &mut Context<Self>) -> Div {
        let count_text = if self.find_bar.query.is_empty() {
            String::new()
        } else if self.find_bar.match_ranges.is_empty() {
            "无匹配".to_string()
        } else {
            let idx = self
                .find_bar
                .active_match
                .min(self.find_bar.match_ranges.len() - 1);
            format!("{} / {}", idx + 1, self.find_bar.match_ranges.len())
        };

        let find_focused =
            self.focus_region == FocusRegion::FindBar && !self.find_bar.focus_replace;
        let repl_focused = self.focus_region == FocusRegion::FindBar && self.find_bar.focus_replace;

        let mut bar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::MD))
            .h(px(FIND_BAR_H))
            .w_full()
            .px(px(space::XL))
            .bg(rgb(colors::BAR))
            .border_t_1()
            .border_color(rgb(colors::BORDER))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w(px(200.0))
                    .px(px(space::MD))
                    .py(px(space::XS))
                    .rounded(px(radius::SM))
                    .bg(rgb(colors::BG))
                    .border_1()
                    .border_color(if find_focused {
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
                            this.focus_region = FocusRegion::FindBar;
                            this.find_bar.focus_replace = false;
                            this.find_bar_select_all = false;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .when(
                                find_focused
                                    && self.find_bar_select_all
                                    && !self.find_bar.query.is_empty(),
                                |d| {
                                    d.px(px(space::XXS))
                                        .rounded(px(radius::XS))
                                        .bg(rgb(colors::TEXT_SELECTION))
                                },
                            )
                            .text_color(rgb(if self.find_bar.query.is_empty() {
                                colors::DIM
                            } else {
                                colors::FG
                            }))
                            .child(if self.find_bar.query.is_empty() {
                                SharedString::from("查找…")
                            } else {
                                SharedString::from(self.find_bar.query.clone())
                            }),
                    )
                    .when(find_focused && !self.find_bar_select_all, |d| {
                        d.child(
                            div()
                                .w(px(1.5))
                                .h(px(14.0))
                                .ml(px(space::HAIR))
                                .bg(rgb(colors::ACCENT)),
                        )
                    }),
            );

        if self.find_bar.show_replace {
            bar = bar
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w(px(180.0))
                        .px(px(space::MD))
                        .py(px(space::XS))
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
                                this.focus_region = FocusRegion::FindBar;
                                this.find_bar.focus_replace = true;
                                this.find_bar_select_all = false;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .when(
                                    repl_focused
                                        && self.find_bar_select_all
                                        && !self.find_bar.replacement.is_empty(),
                                    |d| {
                                        d.px(px(space::XXS))
                                            .rounded(px(radius::XS))
                                            .bg(rgb(colors::TEXT_SELECTION))
                                    },
                                )
                                .text_color(rgb(if self.find_bar.replacement.is_empty() {
                                    colors::DIM
                                } else {
                                    colors::FG
                                }))
                                .child(if self.find_bar.replacement.is_empty() {
                                    SharedString::from("替换为…")
                                } else {
                                    SharedString::from(self.find_bar.replacement.clone())
                                }),
                        )
                        .when(repl_focused && !self.find_bar_select_all, |d| {
                            d.child(
                                div()
                                    .w(px(1.5))
                                    .h(px(14.0))
                                    .ml(px(space::HAIR))
                                    .bg(rgb(colors::ACCENT)),
                            )
                        }),
                )
                .child(mini_action_btn(
                    "find-replace-one",
                    "替换",
                    cx.listener(|this, _, _, cx| {
                        if let Some(range) = this
                            .find_bar
                            .match_ranges
                            .get(this.find_bar.active_match)
                            .cloned()
                        {
                            let r = this.find_bar.replacement.clone();
                            if let Some(id) = this.store.active_id {
                                this.apply_editor_mutation(id, |buf| {
                                    buf.replace_byte_range(range, &r)
                                });
                                this.refresh_find_matches();
                            }
                        }
                        cx.notify();
                    }),
                ))
                .child(mini_action_btn(
                    "find-replace-all",
                    "全部替换",
                    cx.listener(|this, _, _, cx| {
                        let q = this.find_bar.query.clone();
                        let r = this.find_bar.replacement.clone();
                        let cs = this.find_bar.case_sensitive;
                        if let Some(id) = this.store.active_id {
                            let mut replaced = 0;
                            this.apply_editor_mutation(id, |buf| {
                                replaced = buf.replace_all(&q, &r, cs);
                            });
                            this.refresh_find_matches();
                            this.show_toast(format!("已替换 {replaced} 处"));
                        }
                        cx.notify();
                    }),
                ));
        }

        bar.child(mini_action_btn(
            "find-case-toggle",
            if self.find_bar.case_sensitive {
                "Aa ✓"
            } else {
                "Aa"
            },
            cx.listener(|this, _, _, cx| {
                this.find_bar.case_sensitive = !this.find_bar.case_sensitive;
                this.refresh_find_matches();
                cx.notify();
            }),
        ))
        .child(icon_action_btn(
            "find-prev",
            Icon::ChevronUp,
            13.0,
            colors::MUTED,
            false,
            "上一个匹配 (Shift+F3)",
            cx.listener(|this, _, _, cx| {
                this.jump_find_match(false);
                cx.notify();
            }),
        ))
        .child(icon_action_btn(
            "find-next",
            Icon::ChevronDown,
            13.0,
            colors::MUTED,
            false,
            "下一个匹配 (F3)",
            cx.listener(|this, _, _, cx| {
                this.jump_find_match(true);
                cx.notify();
            }),
        ))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(colors::DIM))
                .child(count_text),
        )
        .child(icon_action_btn(
            "find-close",
            Icon::Close,
            12.0,
            colors::MUTED,
            false,
            "关闭查找 (Esc)",
            cx.listener(|this, _, _, cx| {
                this.find_bar.visible = false;
                this.find_bar_select_all = false;
                this.focus_region = FocusRegion::Editor;
                this.sync_preview_for_active_doc();
                cx.notify();
            }),
        ))
    }
}
