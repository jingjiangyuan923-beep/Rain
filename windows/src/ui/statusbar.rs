//! Bottom status bar: Git branch & change count, active terminal count,
//! 30-second micro-indicator sparklines, and active document cursor/encoding metadata.

#![cfg(feature = "ui")]

use crate::core::theme::{colors, font_size, space};
use crate::ui::icons::{icon, Icon};
use crate::ui::state::ModalKind;
use crate::ui::workspace::RioWorkspace;
use gpui::{div, prelude::*, px, rgb, Context, MouseButton, SharedString};

impl RioWorkspace {
    pub(super) fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_git = self
            .store
            .active()
            .and_then(|d| self.git_svc.status_for(&d.path))
            .or_else(|| {
                self.project_root
                    .as_ref()
                    .and_then(|r| self.git_svc.status_for(r))
            });

        let term_count = self.terminals.len();
        let toast_text = self
            .toast
            .as_ref()
            .map(|(t, _)| t.clone())
            .filter(|s| !s.is_empty());

        let left_el = if let Some(t) = toast_text {
            div()
                .text_size(px(font_size::STATUS))
                .text_color(rgb(colors::ACCENT))
                .child(SharedString::from(t))
        } else {
            let mut row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(space::XL))
                .text_size(px(font_size::STATUS))
                .text_color(rgb(colors::MUTED));

            if let Some(st) = active_git {
                if !st.branch.is_empty() {
                    let branch_label = if st.count > 0 {
                        format!("{}  ·  {} 项变更", st.branch, st.count)
                    } else {
                        st.branch.clone()
                    };
                    row = row.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(space::SM))
                            .child(icon(Icon::GitBranch, 12.0, colors::ACCENT))
                            .child(SharedString::from(branch_label)),
                    );
                }
            } else if let Some(ref root) = self.project_root {
                if let Some(name) = root.file_name().and_then(|n| n.to_str()) {
                    row = row.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(space::SM))
                            .child(icon(Icon::Folder, 12.0, colors::MUTED))
                            .child(SharedString::from(name.to_string())),
                    );
                }
            }

            if term_count > 0 {
                row = row.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(space::SM))
                        .child(icon(Icon::Terminal, 12.0, colors::DIM))
                        .child(format!("{term_count} 个终端")),
                );
            }
            row
        };

        let doc_detail =
            if let Some(doc) = self.store.active().filter(|_| {
                self.terminal_layout.mode != crate::core::layout::TerminalMode::Expanded
            }) {
                doc.status_label()
            } else if let Some(term) = self
                .console_layout
                .current()
                .and_then(|id| self.terminals.get(id))
            {
                format!("{}  ·  UTF-8", term.display_title())
            } else {
                String::new()
            };

        let mut stock_strip = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::XL))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.open_modal(
                        ModalKind::Stocks {
                            input: this.prefs.stock_codes.clone(),
                            error: None,
                        },
                        false,
                        window,
                        cx,
                    );
                    cx.notify();
                }),
            );

        for sym in &self.stock_svc.symbols {
            if let Some(q) = self.stock_svc.quotes.get(&sym.code) {
                let sign = if q.change >= 0.0 { "+" } else { "" };
                let mut spark = div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(space::HAIR))
                    .h(px(11.0));
                if let (Some(&min_v), Some(&max_v)) = (
                    q.trend.iter().min_by(|a, b| a.total_cmp(b)),
                    q.trend.iter().max_by(|a, b| a.total_cmp(b)),
                ) {
                    let span = (max_v - min_v).max(1e-6);
                    for &v in q.trend.iter().step_by(2).take(14) {
                        let h = (((v - min_v) / span) * 9.0 + 2.0) as f32;
                        spark = spark.child(div().w(px(1.5)).h(px(h)).bg(rgb(colors::DIM)));
                    }
                }
                stock_strip = stock_strip.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(space::SM))
                        .child(spark)
                        .child(
                            div()
                                .text_size(px(font_size::STATUS))
                                .text_color(rgb(colors::MUTED))
                                .child(format!("{} {sign}{:.2}%", sym.code, q.change)),
                        ),
                );
            } else {
                stock_strip = stock_strip.child(
                    div()
                        .text_size(px(font_size::STATUS))
                        .text_color(rgb(colors::DIM))
                        .child(sym.code.clone()),
                );
            }
        }

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(26.0))
            .w_full()
            .px(px(space::XL))
            .bg(rgb(colors::BAR))
            .border_t_1()
            .border_color(rgb(colors::BORDER))
            .child(left_el)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(space::XXXL))
                    .child(stock_strip)
                    .child(
                        div()
                            .text_size(px(font_size::STATUS))
                            .text_color(rgb(colors::MUTED))
                            .child(SharedString::from(doc_detail)),
                    ),
            )
    }
}
