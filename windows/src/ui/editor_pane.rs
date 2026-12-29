//! Editor pane: document tabs strip, breadcrumb PathBar, preview toolbar & body,
//! virtualized code viewport, in-file Find/Replace bar, and welcome screen.

#![cfg(feature = "ui")]

use crate::core::formats::{FileFormats, PreviewKind};
use crate::core::path_util::format_breadcrumb;
use crate::core::tab_state::{CloseMark, TabState};
use crate::core::theme::{colors, file_style, font_size};
use crate::editor::document::{DocumentBody, OpenDocument};
use crate::editor::view::{render_code_viewport, ViewportParams, LINE_HEIGHT_PX};
use crate::platform::open_with_default_app;
use crate::ui::icons::{icon, rio_badge_image, Icon};
use crate::ui::state::{FocusRegion, TOP_BAR_H};
use crate::ui::widgets::{icon_action_btn, mini_action_btn, seg_btn};
use crate::ui::workspace::RioWorkspace;
use gpui::{
    div, img, prelude::*, px, rgb, Context, Div, ExternalPaths, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, ScrollDelta, ScrollEvent, SharedString, Stateful, Window,
};

impl RioWorkspace {
    pub(super) fn render_editor_area(&self, cx: &mut Context<Self>) -> Div {
        let Some(doc) = self.store.active() else {
            return self.render_welcome(cx);
        };

        // 1. Document Tabs Strip
        let mut tab_strip = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .h(px(34.0))
            .w_full()
            .px(px(8.0))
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
                    .gap(px(6.0))
                    .h(px(26.0))
                    .max_w(px(220.0))
                    .px(px(9.0))
                    .rounded(px(6.0))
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
                            if let Some(prev) = this.store.active_id {
                                if prev != tab_id {
                                    this.trigger_autosave_for(prev);
                                }
                            }
                            this.store.select(tab_id);
                            this.focus_region = FocusRegion::Editor;
                            this.sync_preview_for_active_doc();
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
                            .rounded(px(4.0))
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

        // 2. PathBar (breadcrumb + save notice/conflict controls)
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
            .h(px(28.0))
            .w_full()
            .px(px(14.0))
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
            .gap(px(8.0))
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
                        if let Some(doc) = this.store.active_mut() {
                            let _ = doc.reload_from_disk();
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

        // 3. Optional Preview Toolbar
        let preview_bar = doc
            .preview_kind
            .map(|kind| self.render_preview_bar(doc, kind, cx));

        // 4. Main Editor or Preview Body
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

    fn render_preview_bar(
        &self,
        doc: &OpenDocument,
        kind: PreviewKind,
        cx: &mut Context<Self>,
    ) -> Div {
        let ext = doc
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_uppercase();
        let editable = kind.is_editable(&doc.path);
        let is_xlsx = FileFormats::is_spreadsheet_preview(&doc.path);
        let uses_webview = kind.needs_webview(&doc.path);
        let ext_path = doc.path.clone();

        let mut left = div().flex().flex_row().items_center().gap(px(6.0));
        if editable {
            if kind == PreviewKind::Html {
                left = left
                    .child(seg_btn(
                        "seg-html-src",
                        "源码",
                        !doc.showing_preview,
                        cx.listener(|this, _, window, cx| {
                            this.reclaim_focus(window, cx);
                            if let Some(d) = this.store.active_mut() {
                                let _ = d.ensure_text_loaded();
                                d.showing_preview = false;
                                d.interactive_html = false;
                                let id = d.id;
                                this.teardown_webview();
                                this.schedule_doc_background_tasks(id);
                            }
                            this.focus_region = FocusRegion::Editor;
                            cx.notify();
                        }),
                    ))
                    .child(seg_btn(
                        "seg-html-static",
                        "静态预览",
                        doc.showing_preview && !doc.interactive_html,
                        cx.listener(|this, _, _, cx| {
                            if let Some(d) = this.store.active_mut() {
                                d.showing_preview = true;
                                d.interactive_html = false;
                            }
                            this.sync_preview_for_active_doc();
                            cx.notify();
                        }),
                    ))
                    .child(seg_btn(
                        "seg-html-inter",
                        "交互预览",
                        doc.showing_preview && doc.interactive_html,
                        cx.listener(|this, _, _, cx| {
                            if let Some(d) = this.store.active_mut() {
                                d.showing_preview = true;
                                d.interactive_html = true;
                            }
                            this.sync_preview_for_active_doc();
                            cx.notify();
                        }),
                    ));
            } else if kind == PreviewKind::Markdown {
                left = left
                    .child(seg_btn(
                        "seg-md-src",
                        "源码",
                        !doc.showing_preview,
                        cx.listener(|this, _, window, cx| {
                            this.reclaim_focus(window, cx);
                            if let Some(d) = this.store.active_mut() {
                                let _ = d.ensure_text_loaded();
                                d.showing_preview = false;
                                let id = d.id;
                                this.teardown_webview();
                                this.schedule_doc_background_tasks(id);
                            }
                            this.focus_region = FocusRegion::Editor;
                            cx.notify();
                        }),
                    ))
                    .child(seg_btn(
                        "seg-md-prev",
                        "可编辑预览",
                        doc.showing_preview,
                        cx.listener(|this, _, _, cx| {
                            if let Some(d) = this.store.active_mut() {
                                d.showing_preview = true;
                            }
                            this.sync_preview_for_active_doc();
                            cx.notify();
                        }),
                    ));
            } else if kind == PreviewKind::Office {
                left = left.child(seg_btn(
                    "seg-office-edit",
                    if ext == "PPTX" {
                        "PPTX 演示编辑"
                    } else {
                        "DOCX 正文编辑"
                    },
                    true,
                    cx.listener(|this, _, _, cx| {
                        if let Some(d) = this.store.active_mut() {
                            d.editing_office = true;
                            d.showing_preview = true;
                        }
                        this.sync_preview_for_active_doc();
                        cx.notify();
                    }),
                ));
            }
        }

        let caption = if let Some(ref img) = self.image_cache {
            format!(
                "{ext} · {} × {} ({:.0}%)",
                img.width,
                img.height,
                img.zoom * 100.0
            )
        } else if kind == PreviewKind::Html && doc.showing_preview {
            if doc.interactive_html {
                "已启用内嵌脚本（隔离 CSP）".to_string()
            } else {
                "静态预览（动画请选交互预览）".to_string()
            }
        } else if kind == PreviewKind::Markdown && doc.showing_preview {
            "可直接编辑（自动保存）".to_string()
        } else if kind == PreviewKind::Office && editable {
            "可直接编辑正文（自动保存）".to_string()
        } else if is_xlsx {
            "XLSX 表格 · 只读预览".to_string()
        } else {
            format!("{ext} · 只读")
        };
        left = left.child(
            div()
                .pl(px(8.0))
                .text_size(px(font_size::STATUS))
                .text_color(rgb(colors::MUTED))
                .child(caption),
        );

        let mut right = div().flex().flex_row().items_center().gap(px(4.0));
        if kind == PreviewKind::Markdown && doc.showing_preview {
            for (idx, (label, cmd)) in [("B", "strong"), ("I", "em"), ("</>", "code")]
                .into_iter()
                .enumerate()
            {
                let c = cmd.to_string();
                right = right.child(mini_action_btn(
                    ("md-fmt", idx),
                    label,
                    cx.listener(move |this, _, _, _| {
                        if let Some(ref host) = this.webview_host {
                            host.run_editor_command(&c);
                        }
                    }),
                ));
            }
        }
        let can_zoom = doc.showing_preview
            && kind != PreviewKind::Video
            && !doc.editing_office
            && (kind == PreviewKind::Image || uses_webview);
        if can_zoom {
            right = right
                .child(icon_action_btn(
                    "prev-zoom-out",
                    Icon::ZoomOut,
                    13.5,
                    colors::MUTED,
                    false,
                    "缩小",
                    cx.listener(|this, _, _, cx| {
                        if let Some(ref mut img) = this.image_cache {
                            img.zoom = (img.zoom / 1.15).clamp(0.2, 6.0);
                        } else if let Some(ref mut host) = this.webview_host {
                            host.zoom_by(1.0 / 1.15);
                        }
                        cx.notify();
                    }),
                ))
                .child(icon_action_btn(
                    "prev-zoom-in",
                    Icon::ZoomIn,
                    13.5,
                    colors::MUTED,
                    false,
                    "放大",
                    cx.listener(|this, _, _, cx| {
                        if let Some(ref mut img) = this.image_cache {
                            img.zoom = (img.zoom * 1.15).clamp(0.2, 6.0);
                        } else if let Some(ref mut host) = this.webview_host {
                            host.zoom_by(1.15);
                        }
                        cx.notify();
                    }),
                ))
                .child(icon_action_btn(
                    "prev-zoom-fit",
                    Icon::FitView,
                    13.5,
                    colors::MUTED,
                    false,
                    "重置缩放",
                    cx.listener(|this, _, _, cx| {
                        if let Some(ref mut img) = this.image_cache {
                            img.zoom = 1.0;
                        } else if let Some(ref mut host) = this.webview_host {
                            host.reset_zoom();
                        }
                        cx.notify();
                    }),
                ));
        }
        if uses_webview || kind == PreviewKind::Image {
            right = right.child(icon_action_btn(
                "prev-refresh",
                Icon::Refresh,
                13.0,
                colors::MUTED,
                false,
                "刷新预览",
                cx.listener(|this, _, _, cx| {
                    this.teardown_webview();
                    this.sync_preview_for_active_doc();
                    cx.notify();
                }),
            ));
        }
        right = right.child(
            div()
                .id("preview-ext-open")
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .h(px(24.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(colors::RAISED)))
                .text_size(px(12.0))
                .text_color(rgb(colors::MUTED))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Err(e) = open_with_default_app(&ext_path) {
                            this.show_toast(format!("无法打开外部应用：{e}"));
                            cx.notify();
                        }
                    }),
                )
                .child(icon(Icon::ExternalLink, 12.5, colors::MUTED))
                .child("默认应用"),
        );

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(36.0))
            .w_full()
            .px(px(12.0))
            .bg(rgb(colors::BAR))
            .border_b_1()
            .border_color(rgb(colors::BORDER))
            .child(left)
            .child(right)
    }

    fn render_preview_body(
        &self,
        doc: &OpenDocument,
        kind: PreviewKind,
        cx: &mut Context<Self>,
    ) -> Div {
        if kind == PreviewKind::Image {
            let path = doc.path.clone();
            let zoom = self.image_cache.as_ref().map(|c| c.zoom).unwrap_or(1.0);
            let max_w = (760.0 * zoom).clamp(120.0, 4096.0);
            return div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .w_full()
                .bg(rgb(colors::BG))
                .overflow_hidden()
                .child(img(path).max_w(px(max_w)));
        }

        if kind == PreviewKind::Office && !kind.needs_webview(&doc.path) {
            let p = doc.path.clone();
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .bg(rgb(colors::BG))
                .child(
                    div()
                        .text_size(px(font_size::NOTICE))
                        .text_color(rgb(colors::MUTED))
                        .child("该旧版 Office 格式（.doc / .ppt / .xls）请使用系统默认应用打开。"),
                )
                .child(mini_action_btn(
                    "legacy-office-open",
                    "用系统默认应用打开",
                    cx.listener(move |_, _, _, _| {
                        let _ = open_with_default_app(&p);
                    }),
                ));
        }

        let msg = self.preview_error.clone().unwrap_or_else(|| {
            if self.pending_webview_create.is_some() {
                "正在初始化按需 WebView2 文档预览…".to_string()
            } else {
                "按需 WebView2 预览已挂载…".to_string()
            }
        });
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .w_full()
            .bg(rgb(colors::BG))
            .text_size(px(font_size::STATUS))
            .text_color(rgb(colors::DIM))
            .child(msg)
    }

    fn render_text_or_large_body(&self, doc: &OpenDocument, cx: &mut Context<Self>) -> Div {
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
                let (dx_px, dy_lines) = match ev.delta {
                    ScrollDelta::Lines(p) => {
                        if ev.modifiers.shift && p.y.abs() > p.x.abs() {
                            (-(p.y * 36.0), 0isize)
                        } else {
                            (-(p.x * 28.0), -(p.y * 3.0).round() as isize)
                        }
                    }
                    ScrollDelta::Pixels(p) => {
                        if ev.modifiers.shift && f32::from(p.y).abs() > f32::from(p.x).abs() {
                            (-f32::from(p.y), 0isize)
                        } else {
                            (
                                -f32::from(p.x),
                                -(f32::from(p.y) / LINE_HEIGHT_PX).round() as isize,
                            )
                        }
                    }
                };
                if dx_px.abs() > 0.1 {
                    let cur_x = this.editor_scroll_x.entry(doc_id).or_insert(0.0);
                    *cur_x = (*cur_x + dx_px).clamp(0.0, 20_000.0);
                }
                if dy_lines != 0 {
                    let max_lines = this
                        .store
                        .documents
                        .iter()
                        .find(|d| d.id == doc_id)
                        .map(|d| match &d.body {
                            DocumentBody::Text { buffer, .. } => buffer.len_lines(),
                            DocumentBody::LargeReadOnly(v) => v.line_count(),
                            DocumentBody::FilePreview => 1,
                        })
                        .unwrap_or(1);
                    let cur = this.editor_scroll_lines.entry(doc_id).or_insert(0);
                    let next = (*cur as isize + dy_lines)
                        .clamp(0, max_lines.saturating_sub(1) as isize)
                        as usize;
                    *cur = next;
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
                    .px(px(14.0))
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
                            if let Some(d) =
                                this.store.documents.iter_mut().find(|d| d.id == doc_id)
                            {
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

        let side_w = self
            .active_sidebar_layout()
            .width((self.window_size.0 - 530.0).max(0.0));
        let side_rule = if side_w > 0.0 { 5.0 } else { 0.0 };
        let avail_h = (self.window_size.1 - TOP_BAR_H - 27.0).max(0.0);
        let term_h = self.terminal_layout.height(avail_h);
        let find_h = if self.find_bar.visible { 36.0 } else { 0.0 };
        let editor_h = (avail_h - term_h - 34.0 - 28.0 - find_h).max(LINE_HEIGHT_PX * 12.0);
        let visible_rows = ((editor_h / LINE_HEIGHT_PX).ceil() as usize + 2).max(12);

        let total_lines = match &doc.body {
            DocumentBody::Text { buffer, .. } => buffer.len_lines(),
            DocumentBody::LargeReadOnly(v) => v.line_count(),
            DocumentBody::FilePreview => 1,
        };
        let gutter_w =
            (total_lines.max(1).to_string().len().max(3) as f32 * 8.5 + 24.0).max(48.0);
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
            },
            |line_idx| {
                div()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.close_popups();
                            this.ime_marked = None;
                            this.focus_region = FocusRegion::Editor;
                            this.reclaim_focus(window, cx);
                            let cur_scroll_x =
                                this.editor_scroll_x.get(&doc_id).copied().unwrap_or(0.0);
                            let rel_x = (f32::from(ev.position.x) - side_w - side_rule - gutter_w
                                + cur_scroll_x)
                                .max(0.0);
                            let visual_col = rel_x / 8.6;
                            if let Some(d) =
                                this.store.documents.iter_mut().find(|d| d.id == doc_id)
                            {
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
                    .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                        if this.editor_selecting_doc == Some(doc_id) {
                            let cur_scroll_x =
                                this.editor_scroll_x.get(&doc_id).copied().unwrap_or(0.0);
                            let rel_x = (f32::from(ev.position.x) - side_w - side_rule - gutter_w
                                + cur_scroll_x)
                                .max(0.0);
                            let visual_col = rel_x / 8.6;
                            if let Some(d) =
                                this.store.documents.iter_mut().find(|d| d.id == doc_id)
                            {
                                if let Some(buf) = d.text_buffer_mut() {
                                    let byte_off =
                                        buf.byte_offset_for_visual_col(line_idx, visual_col);
                                    buf.set_cursor(byte_off, true);
                                }
                            }
                            cx.notify();
                        }
                    }))
            },
        );

        container.child(viewport)
    }

    fn render_find_bar(&self, cx: &mut Context<Self>) -> Div {
        let count_text = if self.find_bar.query.is_empty() {
            "".to_string()
        } else if self.find_bar.match_ranges.is_empty() {
            "无匹配".to_string()
        } else {
            let idx = self
                .find_bar
                .active_match
                .min(self.find_bar.match_ranges.len() - 1);
            format!("{} / {}", idx + 1, self.find_bar.match_ranges.len())
        };

        let find_focused = self.focus_region == FocusRegion::FindBar && !self.find_bar.focus_replace;
        let repl_focused = self.focus_region == FocusRegion::FindBar && self.find_bar.focus_replace;

        let mut bar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .h(px(36.0))
            .w_full()
            .px(px(12.0))
            .bg(rgb(colors::BAR))
            .border_t_1()
            .border_color(rgb(colors::BORDER))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w(px(200.0))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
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
                                |d| d.px(px(2.0)).rounded(px(2.0)).bg(rgb(colors::TEXT_SELECTION)),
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
                                .ml(px(1.0))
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
                        .px(px(8.0))
                        .py(px(3.0))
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
                                        d.px(px(2.0))
                                            .rounded(px(2.0))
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
                                    .ml(px(1.0))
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

    fn render_welcome(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(6.0))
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
                    .gap(px(14.0))
                    .mb(px(20.0))
                    .child(img(rio_badge_image()).size(px(42.0)).rounded(px(10.0)))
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
                    this.spawn_terminal(None);
                    this.focus_region = FocusRegion::Terminal;
                    this.reclaim_focus(window, cx);
                    this.sync_terminal_sizes();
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
            .px(px(12.0))
            .rounded(px(7.0))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(colors::RAISED)))
            .on_mouse_down(MouseButton::Left, handler)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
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
                    .px(px(6.5))
                    .py(px(2.0))
                    .rounded(px(4.5))
                    .bg(rgb(0x23262d))
                    .border_1()
                    .border_color(rgb(0x2f333c))
                    .text_size(px(11.5))
                    .text_color(rgb(colors::MUTED))
                    .child(shortcut),
            )
    }
}
