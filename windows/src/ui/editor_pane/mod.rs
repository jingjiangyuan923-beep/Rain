//! Editor pane composition: document tabs strip, breadcrumb path & conflict bar,
//! preview toolbar/body (`preview_pane`), code/log viewport (`code_pane`), and Find/Replace (`find_bar`).

#![cfg(feature = "ui")]

mod code_pane;
mod find_bar;
mod preview_pane;

use crate::core::path_util::format_breadcrumb;
use crate::core::tab_state::{CloseMark, TabState};
use crate::core::theme::{colors, file_style, font_size, radius, space};
use crate::editor::document::OpenDocument;
use crate::ui::icons::{icon, Icon};
use crate::ui::widgets::mini_action_btn;
use crate::ui::workspace::geometry::{BREADCRUMB_H, TAB_STRIP_H};
use crate::ui::workspace::RioWorkspace;
use gpui::{div, prelude::*, px, rgb, Context, Div, ExternalPaths, MouseButton, SharedString};

impl RioWorkspace {
    pub(in crate::ui) fn render_editor_area(&self, cx: &mut Context<Self>) -> Div {
        let Some(doc) = self.store.active() else {
            return self.render_welcome(cx);
        };

        let tab_strip = self.render_tab_strip(cx);
        let path_bar = self.render_path_bar(doc, cx);
        let preview_bar = doc
            .preview_kind
            .map(|kind| self.render_preview_bar(doc, kind, cx));

        let body = if let Some(kind) = doc.preview_kind {
            if doc.showing_preview || doc.editing_office {
                self.render_preview_body(doc, kind, cx)
            } else {
                self.render_text_or_large_body(doc, cx)
            }
        } else {
            self.render_text_or_large_body(doc, cx)
        };

        let mut area = div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .bg(rgb(colors::BG))
            .overflow_hidden()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(first) = paths.paths().first() {
                    if first.is_file() {
                        this.open_file(first.clone(), true);
                        cx.notify();
                    }
                }
            }))
            .child(tab_strip)
            .child(path_bar);

        if let Some(pb) = preview_bar {
            area = area.child(pb);
        }
        area = area.child(body);

        if self.find_bar.visible {
            area = area.child(self.render_find_bar(cx));
        }
        area
    }

    fn render_tab_strip(&self, cx: &mut Context<Self>) -> Div {
        let mut tab_strip = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::XS))
            .h(px(TAB_STRIP_H))
            .w_full()
            .px(px(space::MD))
            .bg(rgb(colors::BAR))
            .border_b_1()
            .border_color(rgb(colors::BORDER))
            .overflow_hidden();

        for d in &self.store.documents {
            let active = self.store.active_id == Some(d.id);
            let change = self.git_svc.change_for(&d.path);
            let mut state = TabState::new(d.id, d.title(), active);
            state.dirty = d.is_dirty();
            state.title_color = change.as_ref().map(|c| c.color());
            let style = file_style(&d.path);
            let tab_id = d.id;
            let close_id = d.id;
            let mid_close_id = d.id;
            let close_mark = state.close_mark(false);
            let group_name = SharedString::from(format!("doc-tab-{tab_id}"));

            let close_el = match close_mark {
                CloseMark::Dot => div()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded_full()
                    .bg(rgb(colors::ACCENT))
                    .into_any_element(),
                CloseMark::Cross => icon(Icon::Close, 11.0, colors::MUTED).into_any_element(),
                CloseMark::Hidden => div()
                    .opacity(0.0)
                    .group_hover(group_name.clone(), |s| s.opacity(1.0))
                    .child(icon(Icon::Close, 11.0, colors::MUTED))
                    .into_any_element(),
            };

            tab_strip = tab_strip.child(
                div()
                    .id(("doc-tab", tab_id as usize))
                    .group(group_name)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(space::SM))
                    .h(px(26.0))
                    .max_w(px(220.0))
                    .px(px(space::LG))
                    .rounded(px(radius::LG))
                    .cursor_pointer()
                    .bg(if active {
                        rgb(colors::RAISED)
                    } else {
                        rgb(colors::BAR)
                    })
                    .hover(|s| s.bg(rgb(colors::RAISED)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.activate_tab(tab_id);
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.close_doc(mid_close_id);
                            cx.notify();
                        }),
                    )
                    .child(icon(
                        Icon::from_file_kind(style.icon),
                        13.5,
                        if active { style.rgb } else { colors::DIM },
                    ))
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(font_size::TAB))
                            .text_color(rgb(state.title_color.unwrap_or(if active {
                                colors::FG
                            } else {
                                colors::MUTED
                            })))
                            .child(SharedString::from(state.title)),
                    )
                    .child(
                        div()
                            .id(("doc-tab-close", tab_id as usize))
                            .flex_shrink_0()
                            .w(px(18.0))
                            .h(px(18.0))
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
                                    this.close_doc(close_id);
                                    cx.notify();
                                }),
                            )
                            .child(close_el),
                    ),
            );
        }
        tab_strip
    }

    fn render_path_bar(&self, doc: &OpenDocument, cx: &mut Context<Self>) -> Div {
        let breadcrumb = format_breadcrumb(&doc.path, self.project_root.as_deref());
        let office_notice = self
            .webview_host
            .as_ref()
            .filter(|h| h.target.doc_id == doc.id)
            .and_then(|h| h.office_session.as_ref())
            .map(|s| (s.message.clone(), s.failed || s.conflict));
        let (notice_text, is_warning) = match office_notice {
            Some((m, w)) if !m.is_empty() => (m, w),
            _ => (
                doc.persistence.save_notice().to_string(),
                doc.persistence.has_warning(),
            ),
        };

        let mut path_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(BREADCRUMB_H))
            .w_full()
            .px(px(space::XXL))
            .bg(rgb(colors::BG))
            .child(
                div()
                    .text_size(px(font_size::STATUS))
                    .text_color(rgb(colors::MUTED))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(SharedString::from(breadcrumb)),
            );

        let mut right_status = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::MD))
            .child(
                div()
                    .text_size(px(font_size::STATUS))
                    .text_color(rgb(if is_warning {
                        colors::WARNING
                    } else {
                        colors::DIM
                    }))
                    .child(SharedString::from(notice_text)),
            );

        if doc.persistence.conflict {
            right_status = right_status
                .child(mini_action_btn(
                    "conflict-reload",
                    "重载磁盘",
                    cx.listener(|this, _, _, cx| {
                        let reloaded_id = this
                            .store
                            .active_mut()
                            .and_then(|d| d.reload_from_disk().ok().map(|()| d.id));
                        if let Some(id) = reloaded_id {
                            if this.find_bar.visible && !this.find_bar.query.is_empty() {
                                this.refresh_find_matches();
                            }
                            this.schedule_doc_background_tasks(id);
                            this.sync_preview_for_active_doc();
                        }
                        cx.notify();
                    }),
                ))
                .child(mini_action_btn(
                    "conflict-overwrite",
                    "覆盖磁盘",
                    cx.listener(|this, _, _, cx| {
                        this.save_active_manual(true);
                        cx.notify();
                    }),
                ));
        }
        path_bar = path_bar.child(right_status);
        path_bar
    }
}
