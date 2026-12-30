//! Preview lifecycle for the active document: the on-demand WebView2 host (Markdown, HTML,
//! PDF, Office, video) and the GPUI-native image preview.
//!
//! WebView2 creation is requested here but executed by the pump outside the entity borrow;
//! a generation counter (`webview_gen`) discards creations that became stale meanwhile.

use super::geometry::{
    BREADCRUMB_H, FIND_BAR_H, MIN_EDITOR_W, PREVIEW_BAR_H, SPLITTER_W, STATUS_BAR_H, TAB_STRIP_H,
};
use super::RioWorkspace;
use crate::core::formats::PreviewKind;
use crate::core::layout::TerminalMode;
#[cfg(windows)]
use crate::platform::is_win11_minimized;
use crate::preview::webview::{PreviewTarget, PreviewWebHost};
use crate::ui::state::{ImagePreviewCache, PendingWebViewCreate, TOP_BAR_H};
#[cfg(windows)]
use raw_window_handle::RawWindowHandle;

/// Whether an existing (or pending) host can keep showing `want` instead of being recreated.
/// The Markdown editor live-syncs edits over IPC, so its revision changes never force a reload.
fn same_preview(have: &PreviewTarget, want: &PreviewTarget) -> bool {
    have.doc_id == want.doc_id
        && have.path == want.path
        && have.kind == want.kind
        && have.interactive_html == want.interactive_html
        && (want.kind == PreviewKind::Markdown || have.revision == want.revision)
}

impl RioWorkspace {
    /// Hides the current host and queues it for destruction outside the entity borrow.
    pub(in crate::ui) fn teardown_webview(&mut self) {
        self.pending_webview_create = None;
        self.webview_gen = self.webview_gen.wrapping_add(1);
        if let Some(host) = self.webview_host.take() {
            host.pause_media();
            host.set_visible(false);
            self.pending_webview_drops.push(host);
        }
        self.preview_error = None;
    }

    /// Installs a freshly created host if it is still wanted. A stale host is hidden and
    /// returned so the caller drops it outside the entity borrow.
    pub(super) fn install_created_webview(
        &mut self,
        gen: u64,
        result: Result<PreviewWebHost, String>,
    ) -> Option<PreviewWebHost> {
        if self.webview_gen != gen {
            return result.ok().inspect(|stale| stale.set_visible(false));
        }
        match result {
            Ok(host) => {
                let (x, y, w, h) = self.compute_preview_rect();
                host.set_bounds(x, y, w, h);
                host.set_visible(self.should_show_webview_now());
                self.webview_host = Some(host);
                self.preview_error = None;
            }
            Err(err) => self.preview_error = Some(err),
        }
        None
    }

    /// WebView2 is a native child window drawn above GPUI, so it must be hidden whenever GPUI
    /// content (menus, modals, maximized terminal) needs to cover the editor area.
    fn should_show_webview_now(&self) -> bool {
        #[cfg(windows)]
        if let Some(RawWindowHandle::Win32(h)) = self.window_handle {
            if is_win11_minimized(h.hwnd.get()) {
                return false;
            }
        }
        if self.terminal_layout.mode == TerminalMode::Expanded
            || self.dragging.is_some()
            || self.modal.is_some()
            || self.popup_menu.is_some()
        {
            return false;
        }
        self.store.active().is_some_and(|doc| {
            doc.preview_kind.is_some_and(|k| {
                (doc.showing_preview || doc.editing_office) && k.needs_webview(&doc.path)
            })
        })
    }

    /// Logical-pixel rectangle `(x, y, width, height)` of the preview surface, mirroring the
    /// flex layout composed in `render`.
    fn compute_preview_rect(&self) -> (f64, f64, f64, f64) {
        let (win_w, win_h) = self.window_size;
        let side_w = self
            .active_sidebar_layout()
            .width((win_w - MIN_EDITOR_W).max(0.0));
        let top_chrome = TOP_BAR_H + TAB_STRIP_H + BREADCRUMB_H + PREVIEW_BAR_H;
        let avail_right_h = (win_h - TOP_BAR_H - STATUS_BAR_H).max(0.0);
        let term_h = self.terminal_layout.height(avail_right_h);
        let split_rule = if self.terminal_layout.mode == TerminalMode::Split {
            SPLITTER_W
        } else {
            0.0
        };
        let find_h = if self.find_bar.visible {
            FIND_BAR_H
        } else {
            0.0
        };
        let x = if side_w > 0.0 {
            side_w + SPLITTER_W
        } else {
            0.0
        };
        // A native child would otherwise eat the mouse-down on a collapsed sidebar grip.
        let x = if self.active_sidebar_layout().collapsed {
            crate::terminal::view::TERM_PAD_X
        } else {
            x
        };
        let w = (win_w - x).max(1.0);
        let h = (win_h - top_chrome - term_h - split_rule - find_h - STATUS_BAR_H).max(1.0);
        (x as f64, top_chrome as f64, w as f64, h as f64)
    }

    /// Reconciles the preview surface with the active document: reuses, repositions, hides,
    /// tears down or (re)creates the WebView2 host, and refreshes the image preview cache.
    pub(in crate::ui) fn sync_preview_for_active_doc(&mut self) {
        self.sync_side_preview();
        self.preview_error = None;
        let Some(doc) = self.store.active() else {
            self.teardown_webview();
            self.image_cache = None;
            return;
        };
        let doc_id = doc.id;
        let kind = doc.preview_kind;
        let previewing = doc.showing_preview || doc.editing_office;
        let needs_webview = kind.is_some_and(|k| previewing && k.needs_webview(&doc.path));
        let is_image = kind == Some(PreviewKind::Image) && doc.showing_preview;
        let path = doc.path.clone();
        let interactive_html = doc.interactive_html;
        let revision = doc.persistence.revision;

        if is_image {
            self.teardown_webview();
            if self.image_cache.as_ref().map(|c| &c.path) != Some(&path) {
                // Reads only the image header, not the pixels.
                self.image_cache =
                    image::image_dimensions(&path)
                        .ok()
                        .map(|(width, height)| ImagePreviewCache {
                            path,
                            width,
                            height,
                            zoom: 1.0,
                        });
            }
            return;
        }
        self.image_cache = None;

        let Some(kind) = kind.filter(|_| needs_webview) else {
            self.teardown_webview();
            return;
        };
        if !self.should_show_webview_now() {
            if let Some(host) = &self.webview_host {
                host.set_visible(false);
            }
            return;
        }

        let rect = self.compute_preview_rect();
        let target = PreviewTarget {
            terminal_preview: false,
            doc_id,
            path,
            kind,
            interactive_html,
            revision,
        };

        if let Some(host) = &self.webview_host {
            if same_preview(&host.target, &target) {
                host.set_bounds(rect.0, rect.1, rect.2, rect.3);
                host.set_visible(true);
                return;
            }
        }
        if let Some(pending) = &mut self.pending_webview_create {
            if same_preview(&pending.target, &target) {
                pending.bounds = rect;
                return;
            }
        }

        self.teardown_webview();
        let Some(parent_handle) = self.window_handle else {
            return;
        };
        let source_text = self
            .store
            .get(doc_id)
            .and_then(|d| d.text_buffer())
            .map(|b| b.to_string_full());
        self.webview_gen = self.webview_gen.wrapping_add(1);
        self.pending_webview_create = Some(PendingWebViewCreate {
            gen: self.webview_gen,
            parent_handle,
            bounds: rect,
            target,
            source_text,
        });
    }
}
