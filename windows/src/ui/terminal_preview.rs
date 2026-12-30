//! A read-only companion to the console, independent of document selection and autosave.
use crate::core::formats::PreviewKind;
use crate::core::layout::TerminalMode;
use crate::core::theme::{colors, space};
use crate::preview::bridge::BridgeEvent;
use crate::preview::webview::{PreviewTarget, PreviewWebHost};
use crate::services::side_preview_loader::{load_side_preview, ImageKind, SidePreviewContent};
use crate::terminal::env::{should_activate_link, ClickModifiers};
use crate::terminal::preview::{path_at, preview_width, supported};
use crate::terminal::view::{TERM_LINE_HEIGHT_PX, TERM_PAD_X, TERM_PAD_Y};
use crate::ui::icons::Icon;
use crate::ui::state::{DragKind, FocusRegion};
use crate::ui::widgets::{icon_action_btn, mini_action_btn};
use crate::ui::workspace::RioWorkspace;
use gpui::{
    div, img, prelude::*, px, rgb, ClickEvent, Context, Div, Image, ImageFormat, MouseButton,
    MouseDownEvent, PathPromptOptions,
};
use std::path::PathBuf;
use std::sync::Arc;

const BAR: f32 = 30.;

#[derive(Default)]
pub(super) struct SidePreview {
    path: Option<PathBuf>,
    pub width: Option<f32>,
    generation: u64,
    host: Option<PreviewWebHost>,
    image: Option<Arc<Image>>,
    error: Option<String>,
    source: bool,
}

/// The renderer's format for a sniffed image kind.
fn image_format(kind: ImageKind) -> ImageFormat {
    match kind {
        ImageKind::Png => ImageFormat::Png,
        ImageKind::Jpeg => ImageFormat::Jpeg,
        ImageKind::Gif => ImageFormat::Gif,
        ImageKind::Webp => ImageFormat::Webp,
        ImageKind::Bmp => ImageFormat::Bmp,
        ImageKind::Tiff => ImageFormat::Tiff,
        ImageKind::Ico => ImageFormat::Ico,
    }
}

impl RioWorkspace {
    pub(super) fn preview_at_click(&mut self, id: u64, event: &ClickEvent, cx: &mut Context<Self>) {
        let ClickEvent::Mouse(mouse) = event else {
            return;
        };
        let m = event.modifiers();
        let mods = ClickModifiers {
            ctrl: m.control,
            shift: m.shift,
            alt: m.alt,
            cmd: m.platform,
        };
        let pos = (
            f32::from(mouse.up.position.x),
            f32::from(mouse.up.position.y),
        );
        if mouse.down.button != MouseButton::Left
            || !should_activate_link(
                Some((mouse.down.position.x.into(), mouse.down.position.y.into())),
                pos,
                mouse.down.click_count as u32,
                mods,
                false,
            )
        {
            return;
        }
        let Some(snapshot) = self.term_snapshots.get(&id).filter(|s| !s.mouse_mode) else {
            return;
        };
        let Some(pane) = self.console_layout.geometry(self.pane_bounds()).pane(id) else {
            return;
        };
        let bounds = self.terminal_bounds();
        let x = pos.0 - bounds.x - pane.x - TERM_PAD_X;
        let y = pos.1 - bounds.y - pane.y - TERM_PAD_Y;
        if x < 0. || y < 0. {
            return;
        }
        let Some(row) = snapshot.lines.get((y / TERM_LINE_HEIGHT_PX) as usize) else {
            return;
        };
        if let Some(path) = self.terminals.get(&id).and_then(|t| {
            path_at(
                row,
                (x / self.glyphs.terminal_advance) as usize,
                &t.current_directory(),
            )
        }) {
            self.open_side_preview(path, cx);
        }
    }

    pub(super) fn pick_side_preview(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("侧边打开 Markdown 或图片".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update(cx, |ws, cx| ws.open_side_preview(path, cx));
                }
            }
        })
        .detach();
    }

    pub(super) fn clear_side_preview(&mut self) {
        let side = &mut self.side_preview;
        side.generation = side.generation.wrapping_add(1);
        if let Some(host) = side.host.take() {
            host.set_visible(false);
            self.pending_webview_drops.push(host);
        }
        side.path = None;
        side.image = None;
        side.error = None;
        side.source = false;
    }

    pub(super) fn close_side_preview(&mut self) {
        self.clear_side_preview();
        self.sync_terminal_sizes();
    }

    fn open_side_preview(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !supported(&path) {
            self.show_toast("请选择 Markdown 或图片文件");
            cx.notify();
            return;
        }
        self.clear_side_preview();
        let generation = self.side_preview.generation;
        self.side_preview.path = Some(path.clone());
        if self.terminal_layout.mode == TerminalMode::Hidden {
            self.terminal_layout.mode = TerminalMode::Split;
        }
        self.focus_region = FocusRegion::Terminal;
        self.sync_preview_for_active_doc();
        self.sync_terminal_sizes();
        cx.notify();
        let work = cx
            .background_executor()
            .spawn(async move { load_side_preview(&path) });
        cx.spawn(async move |this, cx| {
            let content = work.await;
            let Ok(Some((handle, rect, path, source))) = this.update(cx, |ws, cx| {
                if ws.side_preview.generation != generation {
                    return None;
                }
                cx.notify();
                match content {
                    Ok(SidePreviewContent::Image { kind, bytes }) => {
                        ws.side_preview.image =
                            Some(Arc::new(Image::from_bytes(image_format(kind), bytes)))
                    }
                    Ok(SidePreviewContent::Markdown(source)) => {
                        return Some((
                            ws.window_handle?,
                            ws.side_rect(),
                            ws.side_preview.path.clone()?,
                            source,
                        ))
                    }
                    Err(err) => ws.side_preview.error = Some(err),
                }
                None
            }) else {
                return;
            };
            // A native child can pump Win32 messages. Never create or drop it during an entity borrow.
            let target = PreviewTarget {
                doc_id: 0,
                terminal_preview: true,
                path,
                kind: PreviewKind::Markdown,
                interactive_html: false,
                revision: generation,
            };
            let mut result = Some(PreviewWebHost::create(handle, rect, target, Some(&source)));
            let _ = this.update(cx, |ws, cx| {
                if ws.side_preview.generation != generation {
                    return;
                }
                match result.take() {
                    Some(Ok(host)) => ws.side_preview.host = Some(host),
                    Some(Err(err)) => ws.side_preview.error = Some(err),
                    None => return,
                }
                ws.sync_side_preview();
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn reload_side_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.side_preview.path.clone() {
            self.open_side_preview(path, cx);
        }
    }

    pub(super) fn toggle_side_source(&mut self) {
        if let Some(host) = &self.side_preview.host {
            host.toggle_terminal_source();
            self.side_preview.source = !self.side_preview.source;
        }
    }

    pub(super) fn poll_side_preview(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(host) = &mut self.side_preview.host else {
            return false;
        };
        let events = host.drain_events();
        if events.is_empty() {
            return false;
        }
        for event in events {
            if let BridgeEvent::MarkdownChange(value) = event {
                match value.get("action").and_then(|v| v.as_str()) {
                    Some("source") => self.toggle_side_source(),
                    Some("reload") => self.reload_side_preview(cx),
                    Some("close") => self.close_side_preview(),
                    _ => {}
                }
            }
        }
        true
    }

    pub(super) fn side_width(&self) -> f32 {
        let bounds = self.terminal_bounds();
        if self.side_preview.path.is_none() || bounds.h <= BAR {
            return 0.;
        }
        preview_width(bounds.w, self.side_preview.width)
    }

    fn side_rect(&self) -> (f64, f64, f64, f64) {
        let bounds = self.terminal_bounds();
        let width = self.side_width();
        (
            (self.window_size.0 - width) as f64,
            (bounds.y + BAR) as f64,
            width as f64,
            (bounds.h - BAR).max(0.) as f64,
        )
    }

    pub(super) fn sync_side_preview(&self) {
        if let Some(host) = &self.side_preview.host {
            let (x, y, w, h) = self.side_rect();
            let visible = w > 0.
                && h > 0.
                && self.modal.is_none()
                && self.popup_menu.is_none()
                && self.dragging.is_none();
            if visible {
                host.set_bounds(x, y, w, h);
            }
            host.set_visible(visible);
        }
    }

    pub(super) fn render_side_preview(&self, body: Div, cx: &mut Context<Self>) -> Div {
        let width = self.side_width();
        if width <= 0. {
            return body;
        }
        let side = &self.side_preview;
        let title = side
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut header = div()
            .flex()
            .items_center()
            .h(px(BAR))
            .flex_shrink_0()
            .px(px(space::SM))
            .bg(rgb(colors::BAR))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.))
                    .child(title),
            );
        if side.host.is_some() {
            header = header.child(mini_action_btn(
                "side-source",
                if side.source { "预览" } else { "源码" },
                cx.listener(|this, _, window, cx| {
                    this.reclaim_focus(window, cx);
                    this.toggle_side_source();
                    cx.notify();
                }),
            ));
        }
        header = header
            .child(icon_action_btn(
                "side-reload",
                Icon::Refresh,
                13.,
                colors::MUTED,
                false,
                "重新载入 (Ctrl+Alt+R)",
                cx.listener(|this, _, window, cx| {
                    this.reclaim_focus(window, cx);
                    this.reload_side_preview(cx);
                }),
            ))
            .child(icon_action_btn(
                "side-close",
                Icon::Close,
                12.,
                colors::MUTED,
                false,
                "关闭侧边预览 (Ctrl+Shift+B)",
                cx.listener(|this, _, window, cx| {
                    this.reclaim_focus(window, cx);
                    this.close_side_preview();
                    cx.notify();
                }),
            ));
        let mut content = div()
            .flex()
            .flex_1()
            .min_h(px(0.))
            .overflow_hidden()
            .items_center()
            .justify_center()
            .text_color(rgb(colors::MUTED))
            .text_size(px(13.));
        if let Some(image) = &side.image {
            content = content.child(img(image.clone()).size_full());
        } else if let Some(msg) = &side.error {
            content = content.child(msg.clone());
        } else if side.host.is_none() {
            content = content.child("正在载入…");
        }
        let panel = div()
            .absolute()
            .right(px(0.))
            .top(px(0.))
            .h_full()
            .w(px(width))
            .flex()
            .flex_col()
            .bg(rgb(colors::BG))
            .child(header)
            .child(content);
        let divider = div()
            .absolute()
            .right(px(width))
            .top(px(0.))
            .h_full()
            .w(px(crate::ui::workspace::geometry::SPLITTER_W))
            .bg(rgb(colors::BORDER))
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, _| {
                    this.begin_drag(DragKind::Preview, ev.position.x.into());
                }),
            );
        body.child(divider).child(panel)
    }
}
