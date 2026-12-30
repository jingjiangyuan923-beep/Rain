//! Virtualized code & large-log viewport container (2D wheel scrolling, click/drag selection)
//! and the empty-workspace welcome screen.

use crate::core::editor_geometry;
use crate::core::scroll::{clamp_scroll_offset, scroll_editor_delta, ScrollSurface};
use crate::core::theme::{colors, font_size, radius, space};
use crate::editor::document::{DocumentBody, OpenDocument};
use crate::editor::view::{render_code_viewport, ViewportParams, LINE_HEIGHT_PX};
use crate::ui::icons::{icon, rio_badge_image, Icon};
use crate::ui::state::FocusRegion;
use crate::ui::widgets::mini_action_btn;
use crate::ui::workspace::{gpui_wheel_delta, RioWorkspace};
use gpui::{
    div, img, prelude::*, px, rgb, Context, Div, ExternalPaths, FontWeight, MouseButton,
    MouseDownEvent, ScrollEvent, Stateful, Window,
};

impl RioWorkspace {
    pub(super) fn render_text_or_large_body(
        &self,
        doc: &OpenDocument,
        cx: &mut Context<Self>,
    ) -> Div {
        let doc_id = doc.id;
        let scroll_line = self.editor_scroll_lines.get(&doc_id).copied().unwrap_or(0);
        let scroll_x_px = self.editor_scroll_x.get(&doc_id).copied().unwrap_or(0.0);
        let editor_focused = self.focus_region == FocusRegion::Editor;

        let mut container = div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                let (dx_px, dy_rows) = scroll_editor_delta(
                    gpui_wheel_delta(ev.delta),
                    ev.modifiers.shift,
                    LINE_HEIGHT_PX,
                );
                let dy_lines = this.wheel.rows(ScrollSurface::Editor(doc_id), dy_rows);
                if dx_px.abs() > 0.1 {
                    let cur_x = this.editor_scroll_x.entry(doc_id).or_insert(0.0);
                    *cur_x = (*cur_x + dx_px).clamp(0.0, 20_000.0);
                }
                if dy_lines != 0 {
                    let max_lines = this
                        .store
                        .get(doc_id)
                        .map(|d| match &d.body {
                            DocumentBody::Text { buffer, .. } => buffer.len_lines(),
                            DocumentBody::LargeReadOnly(v) => v.line_count(),
                            DocumentBody::FilePreview => 1,
                        })
                        .unwrap_or(1);
                    let cur = this.editor_scroll_lines.entry(doc_id).or_insert(0);
                    *cur = clamp_scroll_offset(*cur, dy_lines, max_lines, 1);
                }
                cx.notify();
            }));

        if let DocumentBody::LargeReadOnly(view) = &doc.body {
            let mb = view.byte_len() as f64 / (1024.0 * 1024.0);
            let idx_text = if view.index.complete {
                format!("索引完成（{} 行）", view.line_count())
            } else {
                "正在后台构建稀疏行索引…".to_string()
            };
            container = container.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(32.0))
                    .px(px(space::XXL))
                    .bg(rgb(colors::BAR))
                    .border_b_1()
                    .border_color(rgb(colors::BORDER))
                    .child(
                        div()
                            .text_size(px(font_size::STATUS))
                            .text_color(rgb(colors::WARNING))
                            .child(format!("只读分块视图（{mb:.1} MB）· {idx_text}")),
                    )
                    .child(mini_action_btn(
                        "large-promote-edit",
                        "转为完整编辑",
                        cx.listener(move |this, _, _, cx| {
                            if let Some(d) = this.store.get_mut(doc_id) {
                                if let Err(e) = d.ensure_text_loaded() {
                                    this.show_toast(format!("载入编辑失败：{e}"));
                                } else {
                                    this.schedule_doc_background_tasks(doc_id);
                                }
                            }
                            cx.notify();
                        }),
                    )),
            );
        }

        let side_w = self.sidebar_width();
        let visible_rows = self.editor_rows().render;

        let total_lines = match &doc.body {
            DocumentBody::Text { buffer, .. } => buffer.len_lines(),
            DocumentBody::LargeReadOnly(v) => v.line_count(),
            DocumentBody::FilePreview => 1,
        };
        let gutter_w = self.doc_gutter_w(total_lines);
        let code_origin = editor_geometry::code_origin_x(side_w, gutter_w);
        let advance = self.glyphs.code_advance;
        let find_matches: &[std::ops::Range<usize>] = if self.find_bar.visible {
            &self.find_bar.match_ranges
        } else {
            &[]
        };
        let active_find_match = if self.find_bar.visible && !self.find_bar.match_ranges.is_empty() {
            Some(
                self.find_bar
                    .active_match
                    .min(self.find_bar.match_ranges.len() - 1),
            )
        } else {
            None
        };

        let viewport = render_code_viewport(
            doc,
            ViewportParams {
                scroll_line,
                scroll_x_px,
                visible_rows,
                editor_focused,
                find_matches,
                active_find_match,
                gutter_w,
            },
            |line_idx| {
                div().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        this.close_popups();
                        this.ime_marked = None;
                        this.focus_region = FocusRegion::Editor;
                        this.reclaim_focus(window, cx);
                        let cur_scroll_x =
                            this.editor_scroll_x.get(&doc_id).copied().unwrap_or(0.0);
                        let visual_col = editor_geometry::pointer_visual_col(
                            f32::from(ev.position.x),
                            code_origin,
                            cur_scroll_x,
                            advance,
                        );
                        if let Some(d) = this.store.get_mut(doc_id) {
                            if let Some(buf) = d.text_buffer_mut() {
                                if ev.click_count >= 3 {
                                    buf.select_line_at(line_idx + 1);
                                    this.editor_selecting_doc = None;
                                } else if ev.click_count == 2 {
                                    let byte_off =
                                        buf.byte_offset_for_visual_col(line_idx, visual_col);
                                    buf.set_cursor(byte_off, false);
                                    let (l1, c1) = buf.cursor_line_col();
                                    buf.select_word_at_line_col(l1, c1);
                                    this.editor_selecting_doc = None;
                                } else {
                                    let byte_off =
                                        buf.byte_offset_for_visual_col(line_idx, visual_col);
                                    buf.set_cursor(byte_off, ev.modifiers.shift);
                                    this.editor_selecting_doc = Some(doc_id);
                                }
                            }
                        }
                        cx.notify();
                    }),
                )
            },
        );

        container.child(viewport)
    }

    pub(super) fn render_welcome(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(space::SM))
            .bg(rgb(colors::BG))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(first) = paths.paths().first() {
                    if first.is_dir() {
                        this.open_project_folder(first.clone());
                    } else if first.is_file() {
                        this.open_file(first.clone(), true);
                    }
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(space::XXL))
                    .mb(px(space::HUGE))
                    .child(
                        img(rio_badge_image())
                            .size(px(42.0))
                            .rounded(px(radius::XL)),
                    )
                    .child(
                        div()
                            .text_size(px(34.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(colors::FG))
                            .child("Rio"),
                    ),
            )
            .child(self.welcome_row(
                "welcome-new",
                Icon::NewWindow,
                "打开新项目",
                "Ctrl+N",
                cx.listener(|this, _, _, cx| {
                    this.pick_folder_dialog(true, cx);
                }),
            ))
            .child(self.welcome_row(
                "welcome-open",
                Icon::Folder,
                "打开文件夹",
                "Ctrl+O",
                cx.listener(|this, _, _, cx| {
                    this.pick_folder_dialog(false, cx);
                }),
            ))
            .when(self.project_root.is_some(), |d| {
                d.child(self.welcome_row(
                    "welcome-quick-open",
                    Icon::Search,
                    "快速打开文件",
                    "Ctrl+P",
                    cx.listener(|this, _, window, cx| {
                        this.open_quick_open_modal(window, cx);
                        cx.notify();
                    }),
                ))
            })
            .child(self.welcome_row(
                "welcome-term",
                Icon::Terminal,
                "新建终端",
                "Ctrl+T",
                cx.listener(|this, _, window, cx| {
                    this.reclaim_focus(window, cx);
                    this.spawn_terminal(None);
                    cx.notify();
                }),
            ))
    }

    fn welcome_row(
        &self,
        id: &'static str,
        ic: Icon,
        label: &'static str,
        shortcut: &'static str,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w(px(252.0))
            .h(px(36.0))
            .px(px(space::XL))
            .rounded(px(radius::LG))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(colors::RAISED)))
            .on_mouse_down(MouseButton::Left, handler)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(space::LG))
                    .child(icon(ic, 15.5, colors::ACCENT))
                    .child(
                        div()
                            .text_size(px(font_size::UI))
                            .text_color(rgb(colors::FG))
                            .child(label),
                    ),
            )
            .child(
                div()
                    .px(px(space::SM))
                    .py(px(space::XXS))
                    .rounded(px(radius::SM))
                    .bg(rgb(0x23262d))
                    .border_1()
                    .border_color(rgb(0x2f333c))
                    .text_size(px(11.5))
                    .text_color(rgb(colors::MUTED))
                    .child(shortcut),
            )
    }
}
