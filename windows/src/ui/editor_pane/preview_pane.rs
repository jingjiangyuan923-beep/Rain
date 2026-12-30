//! Document preview toolbar (HTML / Markdown / Office mode toggles, zoom, external open)
//! and on-demand WebView2 / native GPUI image preview body.

use crate::core::formats::{FileFormats, PreviewKind};
use crate::core::theme::{colors, font_size, radius, space};
use crate::editor::document::OpenDocument;
use crate::platform::open_with_default_app;
use crate::ui::icons::{icon, Icon};
use crate::ui::state::FocusRegion;
use crate::ui::widgets::{icon_action_btn, mini_action_btn, seg_btn};
use crate::ui::workspace::geometry::PREVIEW_BAR_H;
use crate::ui::workspace::RioWorkspace;
use gpui::{div, img, prelude::*, px, rgb, Context, Div, MouseButton};

impl RioWorkspace {
    pub(super) fn render_preview_bar(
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

        let mut left = div().flex().flex_row().items_center().gap(px(space::SM));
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
                .pl(px(space::MD))
                .text_size(px(font_size::STATUS))
                .text_color(rgb(colors::MUTED))
                .child(caption),
        );

        let mut right = div().flex().flex_row().items_center().gap(px(space::XS));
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
                .gap(px(space::SM))
                .h(px(24.0))
                .px(px(space::MD))
                .rounded(px(radius::MD))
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
            .h(px(PREVIEW_BAR_H))
            .w_full()
            .px(px(space::XL))
            .bg(rgb(colors::BAR))
            .border_b_1()
            .border_color(rgb(colors::BORDER))
            .child(left)
            .child(right)
    }

    pub(super) fn render_preview_body(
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
                .gap(px(space::XL))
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
}
