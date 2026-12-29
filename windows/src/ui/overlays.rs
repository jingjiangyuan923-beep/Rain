//! Floating overlay views: modal dialogs, popup menus, and modal submission logic.

#![cfg(feature = "ui")]

use crate::core::files::{create_entry, rename_entry};
use crate::core::formats::PreviewKind;
use crate::core::layout::TerminalMode;
use crate::core::path_util::{format_breadcrumb, ShellKind};
use crate::core::search::fuzzy_match_path;
use crate::core::stocks::StockSymbol;
use crate::core::theme::{colors, file_style, font_size};
use crate::editor::document::DocumentBody;
use crate::platform::{move_to_trash, open_with_default_app, reveal_in_file_manager};
use crate::services::BgMessage;
use crate::terminal::env::{ShellChoice, ShellLaunchSpec};
use crate::ui::icons::{icon, rio_badge_image, Icon};
use crate::ui::state::{FocusRegion, ModalKind, PopupMenu, TOP_BAR_H};
use crate::ui::widgets::{mini_action_btn, modal_input_box, popup_item, popup_sep};
use crate::ui::workspace::RioWorkspace;
use gpui::{
    div, img, prelude::*, px, rgb, rgba, AnyElement, ClipboardItem, Context, Div, FontWeight,
    MouseButton, SharedString, Window,
};
use std::path::PathBuf;
use std::thread;

impl RioWorkspace {
    pub(super) fn open_modal(
        &mut self,
        modal: ModalKind,
        select_all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup_menu = None;
        self.modal = Some(modal);
        self.modal_select_all = select_all;
        self.focus_region = FocusRegion::Modal;
        self.reclaim_focus(window, cx);
        self.sync_preview_for_active_doc();
    }

    pub(super) fn open_popup(
        &mut self,
        popup: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup_menu = Some(popup);
        self.reclaim_focus(window, cx);
        self.sync_preview_for_active_doc();
    }

    pub(super) fn close_popups(&mut self) {
        if self.popup_menu.is_some() {
            self.popup_menu = None;
            self.sync_preview_for_active_doc();
        }
    }

    pub(super) fn open_new_entry_modal(
        &mut self,
        parent: PathBuf,
        is_folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial = if is_folder {
            "未命名文件夹".to_string()
        } else {
            "未命名.txt".to_string()
        };
        self.open_modal(
            ModalKind::NewEntry {
                parent,
                is_folder,
                input: initial,
                error: None,
            },
            true,
            window,
            cx,
        );
    }

    pub(super) fn open_rename_entry_modal(
        &mut self,
        source: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial = source
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        self.open_modal(
            ModalKind::RenameEntry {
                source,
                input: initial,
                error: None,
            },
            true,
            window,
            cx,
        );
    }

    pub(super) fn quick_open_matches(&self, query: &str) -> Vec<(PathBuf, String)> {
        let root = self.project_root.as_deref();
        let mut scored: Vec<(i32, PathBuf, String)> = self
            .project_files
            .iter()
            .filter_map(|path| {
                let rel = root
                    .and_then(|r| path.strip_prefix(r).ok())
                    .unwrap_or(path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let score = fuzzy_match_path(query, &rel)?;
                Some((score, path.clone(), rel))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.len().cmp(&b.2.len())));
        scored
            .into_iter()
            .take(10)
            .map(|(_, path, rel)| (path, rel))
            .collect()
    }

    pub(super) fn submit_modal(&mut self) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        match modal {
            ModalKind::About => {}
            ModalKind::QuickOpen { input, selected } => {
                let matches = self.quick_open_matches(&input);
                if let Some((path, _)) = matches
                    .get(selected.min(matches.len().saturating_sub(1)))
                    .cloned()
                {
                    self.open_file(path, true);
                }
            }
            ModalKind::GoToLine { input, .. } => {
                let trimmed = input.trim();
                let mut parts = trimmed.split(':');
                let parsed_line = parts.next().and_then(|s| s.trim().parse::<usize>().ok());
                let parsed_col = parts
                    .next()
                    .map(|s| s.trim().parse::<usize>().ok())
                    .unwrap_or(Some(1));
                match (parsed_line, parsed_col) {
                    (Some(line), Some(col)) if line >= 1 && col >= 1 && parts.next().is_none() => {
                        if let Some(doc_id) = self.store.active_id {
                            if let Some(doc) =
                                self.store.documents.iter_mut().find(|d| d.id == doc_id)
                            {
                                match &mut doc.body {
                                    DocumentBody::Text { buffer, .. } => {
                                        buffer.move_to_line_col(line, col, false);
                                    }
                                    DocumentBody::LargeReadOnly(view) => {
                                        let target = line
                                            .saturating_sub(1)
                                            .min(view.line_count().saturating_sub(1));
                                        self.editor_scroll_lines.insert(doc_id, target);
                                    }
                                    DocumentBody::FilePreview => {}
                                }
                            }
                            self.center_cursor_in_viewport(doc_id);
                        }
                    }
                    _ => {
                        self.modal = Some(ModalKind::GoToLine {
                            input,
                            error: Some("请输入有效行号或 行:列（如 42 或 42:10）".into()),
                        });
                        return;
                    }
                }
            }
            ModalKind::Stocks { input, .. } => match StockSymbol::parse_list(&input) {
                Some(symbols) => {
                    self.stock_svc.set_symbols(symbols);
                    self.prefs.stock_codes = input.trim().to_string();
                    self.prefs.save();
                }
                None => {
                    self.modal = Some(ModalKind::Stocks {
                        input,
                        error: Some(
                            "最多输入 3 个不重复的股票代码（如 600519 00700 AAPL）".into(),
                        ),
                    });
                    return;
                }
            },
            ModalKind::NewEntry {
                parent,
                is_folder,
                input,
                ..
            } => match create_entry(&parent, input.trim(), is_folder) {
                Ok(created) => {
                    let git_dirs = self.tree.expand_and_reveal(&parent, Some(&created));
                    for g in git_dirs {
                        self.git_svc.discover_for(&g, &self.bg_tx);
                    }
                    self.refresh_all_git();
                    self.refresh_project_files_index();
                    let should_open = !is_folder
                        && PreviewKind::from_path(&created)
                            .map(|k| k.is_text_backed())
                            .unwrap_or(true);
                    if should_open {
                        self.open_file(created, true);
                    } else {
                        self.focus_region = FocusRegion::Explorer;
                    }
                }
                Err(e) => {
                    self.modal = Some(ModalKind::NewEntry {
                        parent,
                        is_folder,
                        input,
                        error: Some(e.to_string()),
                    });
                    return;
                }
            },
            ModalKind::RenameEntry { source, input, .. } => {
                self.flush_all_dirty_sync();
                match rename_entry(&source, input.trim()) {
                    Ok(target) => {
                        self.store.relocate_prefix(&source, Some(&target));
                        let parent = target.parent().unwrap_or(&target).to_path_buf();
                        let git_dirs = self.tree.expand_and_reveal(&parent, Some(&target));
                        for g in git_dirs {
                            self.git_svc.discover_for(&g, &self.bg_tx);
                        }
                        self.refresh_all_git();
                        self.refresh_project_files_index();
                    }
                    Err(e) => {
                        self.modal = Some(ModalKind::RenameEntry {
                            source,
                            input,
                            error: Some(e.to_string()),
                        });
                        return;
                    }
                }
            }
            ModalKind::RenameTerminal { term_id, input } => {
                if let Some(term) = self.terminals.get_mut(&term_id) {
                    let trimmed = input.trim();
                    term.custom_name = if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    };
                }
            }
            ModalKind::ConfirmDelete { path } => {
                self.flush_all_dirty_sync();
                let tx = self.bg_tx.clone();
                thread::spawn(move || {
                    let error = move_to_trash(&path).err();
                    let _ = tx.send(BgMessage::TrashDone { path, error });
                });
            }
            ModalKind::ConfirmReplaceAll { hits, replacement } => {
                self.execute_project_replace(&hits, &replacement);
            }
            ModalKind::ConfirmCloseTerminal { term_id } => {
                self.close_terminal(term_id, true);
            }
            ModalKind::ConfirmSwitchProject { folder } => {
                self.open_project_folder(folder);
            }
        }
        self.modal_select_all = false;
        if self.store.active().is_none() && self.terminal_layout.mode != TerminalMode::Hidden {
            self.focus_region = FocusRegion::Terminal;
        } else if self.focus_region == FocusRegion::Modal {
            self.focus_region = FocusRegion::Editor;
        }
        self.sync_preview_for_active_doc();
    }

    pub(super) fn render_modal(&self, modal: &ModalKind, cx: &mut Context<Self>) -> Div {
        let card_w = if matches!(modal, ModalKind::QuickOpen { .. }) {
            540.0
        } else {
            430.0
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w(px(card_w))
            .p(px(20.0))
            .rounded(px(10.0))
            .bg(rgb(colors::BAR))
            .border_1()
            .border_color(rgb(colors::BORDER))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                }),
            );

        match modal {
            ModalKind::QuickOpen { input, selected } => {
                let matches = self.quick_open_matches(input);
                let active_idx = if matches.is_empty() {
                    0
                } else {
                    (*selected).min(matches.len() - 1)
                };
                let mut list = div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .max_h(px(300.0))
                    .overflow_hidden();

                if self.project_root.is_none() {
                    list = list.child(
                        div()
                            .px(px(8.0))
                            .py(px(10.0))
                            .text_size(px(12.5))
                            .text_color(rgb(colors::DIM))
                            .child("请先打开项目文件夹 (Ctrl+O)"),
                    );
                } else if matches.is_empty() {
                    list = list.child(
                        div()
                            .px(px(8.0))
                            .py(px(10.0))
                            .text_size(px(12.5))
                            .text_color(rgb(colors::DIM))
                            .child(if self.project_files.is_empty() {
                                "正在后台索引项目文件…"
                            } else {
                                "无匹配文件"
                            }),
                    );
                } else {
                    for (idx, (path, rel)) in matches.into_iter().enumerate() {
                        let is_sel = idx == active_idx;
                        let style = file_style(&path);
                        let file_name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&rel)
                            .to_string();
                        let dir_hint = rel
                            .rsplit_once('/')
                            .map(|(dir, _)| dir.to_string())
                            .unwrap_or_default();
                        let open_path = path.clone();
                        list = list.child(
                            div()
                                .id(("quick-open-item", idx))
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .h(px(28.0))
                                .px(px(9.0))
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .bg(if is_sel {
                                    rgb(colors::SELECTED)
                                } else {
                                    rgb(colors::BAR)
                                })
                                .hover(|s| s.bg(rgb(colors::RAISED)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.modal = None;
                                        this.modal_select_all = false;
                                        this.reclaim_focus(window, cx);
                                        this.open_file(open_path.clone(), true);
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .overflow_hidden()
                                        .child(icon(Icon::from_file_kind(style.icon), 14.0, style.rgb))
                                        .child(
                                            div()
                                                .text_size(px(font_size::UI))
                                                .text_color(rgb(colors::FG))
                                                .whitespace_nowrap()
                                                .child(SharedString::from(file_name)),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(rgb(colors::DIM))
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .child(SharedString::from(dir_hint)),
                                ),
                        );
                    }
                }

                card = card
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(14.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(colors::FG))
                                    .child("快速打开文件"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(rgb(colors::DIM))
                                    .child(format!("{} 个文件 · ↑↓ 选择 · Enter 打开", self.project_files.len())),
                            ),
                    )
                    .child(modal_input_box(
                        input,
                        "输入文件名或路径片段（支持模糊匹配）…",
                        self.modal_select_all,
                    ))
                    .child(list);
            }
            ModalKind::GoToLine { input, error } => {
                let total = self
                    .store
                    .active()
                    .map(|d| match &d.body {
                        DocumentBody::Text { buffer, .. } => buffer.len_lines(),
                        DocumentBody::LargeReadOnly(v) => v.line_count(),
                        DocumentBody::FilePreview => 1,
                    })
                    .unwrap_or(1);
                card = card
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::FG))
                            .child("跳转到行"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(colors::MUTED))
                            .child(format!("输入行号（1–{total}）或 行:列（如 42:10）：")),
                    )
                    .child(modal_input_box(input, "例如 42 或 42:10", self.modal_select_all))
                    .when_some(error.clone(), |d, err| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(colors::WARNING))
                                .child(err),
                        )
                    });
            }
            ModalKind::About => {
                card = card
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(img(rio_badge_image()).size(px(38.0)).rounded(px(9.0)))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(colors::FG))
                                    .child(format!("Rio {}", env!("CARGO_PKG_VERSION"))),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(colors::MUTED))
                            .child("RainIDE Windows 11 原生版 · Rust + GPUI + Tree-sitter + ConPTY"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(colors::ACCENT))
                            .child("https://github.com/jingjiangyuan923/Rain"),
                    );
            }
            ModalKind::Stocks { input, error } => {
                card = card
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::FG))
                            .child("微指标设置"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(colors::MUTED))
                            .child("输入最多 3 个股票代码，空格或逗号分隔（如 600519 00700 AAPL），留空关闭："),
                    )
                    .child(modal_input_box(
                        input,
                        "例如 600519 00700 AAPL",
                        self.modal_select_all,
                    ))
                    .when_some(error.clone(), |d, err| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(colors::WARNING))
                                .child(err),
                        )
                    });
            }
            ModalKind::NewEntry {
                parent,
                is_folder,
                input,
                error,
            } => {
                let loc = format_breadcrumb(parent, self.project_root.as_deref());
                card = card
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::FG))
                            .child(if *is_folder { "新建文件夹" } else { "新建文件" }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(colors::MUTED))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(format!("位置  {loc}")),
                    )
                    .child(modal_input_box(
                        input,
                        if *is_folder {
                            "输入文件夹名称…"
                        } else {
                            "输入文件名…"
                        },
                        self.modal_select_all,
                    ))
                    .when_some(error.clone(), |d, err| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(colors::WARNING))
                                .child(err),
                        )
                    });
            }
            ModalKind::RenameEntry { input, error, .. } => {
                card = card
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::FG))
                            .child("重命名"),
                    )
                    .child(modal_input_box(input, "输入新名称…", self.modal_select_all))
                    .when_some(error.clone(), |d, err| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(colors::WARNING))
                                .child(err),
                        )
                    });
            }
            ModalKind::RenameTerminal { input, .. } => {
                card = card
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::FG))
                            .child("重命名终端（留空恢复自动命名）"),
                    )
                    .child(modal_input_box(
                        input,
                        "留空则恢复默认名称…",
                        self.modal_select_all,
                    ));
            }
            ModalKind::ConfirmDelete { path } => {
                card = card
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::FG))
                            .child("确认移到回收站？"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(rgb(colors::MUTED))
                            .child(path.display().to_string()),
                    );
            }
            ModalKind::ConfirmReplaceAll { hits, replacement } => {
                card = card
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::WARNING))
                            .child(format!("确认替换 {} 处匹配？", hits.len())),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(rgb(colors::MUTED))
                            .child(format!(
                                "项目替换会直接写入磁盘，无法统一撤销。替换内容：\"{}\"",
                                replacement
                            )),
                    );
            }
            ModalKind::ConfirmCloseTerminal { .. } => {
                card = card
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::WARNING))
                            .child("终端仍有任务在运行，确认关闭？"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(rgb(colors::MUTED))
                            .child("关闭将通过 Windows Job Object 结束该会话及其子进程。"),
                    );
            }
            ModalKind::ConfirmSwitchProject { folder } => {
                card = card
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::WARNING))
                            .child("当前终端仍有任务运行，确认切换项目？"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(rgb(colors::MUTED))
                            .child(format!("切换至：{}", folder.display())),
                    );
            }
        }

        card = card.child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.0))
                .child(mini_action_btn(
                    "modal-cancel",
                    "取消 (Esc)",
                    cx.listener(|this, _, _, cx| {
                        this.modal = None;
                        this.modal_select_all = false;
                        this.focus_region = if this.store.active().is_none()
                            && this.terminal_layout.mode != TerminalMode::Hidden
                        {
                            FocusRegion::Terminal
                        } else {
                            FocusRegion::Editor
                        };
                        this.sync_preview_for_active_doc();
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .id("modal-ok")
                        .px(px(12.0))
                        .py(px(5.0))
                        .rounded(px(5.0))
                        .bg(rgb(colors::SELECTED))
                        .text_size(px(12.5))
                        .text_color(rgb(colors::FG))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(0x374963)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.submit_modal();
                                cx.notify();
                            }),
                        )
                        .child("确定 (Enter)"),
                ),
        );

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x0000_0088))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.modal = None;
                    this.modal_select_all = false;
                    this.focus_region = if this.store.active().is_none()
                        && this.terminal_layout.mode != TerminalMode::Hidden
                    {
                        FocusRegion::Terminal
                    } else {
                        FocusRegion::Editor
                    };
                    this.sync_preview_for_active_doc();
                    cx.notify();
                }),
            )
            .child(card)
    }

    pub(super) fn render_popup_menu(&self, menu: &PopupMenu, cx: &mut Context<Self>) -> Div {
        let (raw_x, raw_y, menu_w, mut items): (f32, f32, f32, Vec<AnyElement>) = match menu {
            PopupMenu::TopMenu { name, x } => {
                let mut rows = Vec::new();
                match *name {
                    "文件" => {
                        if let Some(parent) = self
                            .selected_parent_dir()
                            .or_else(|| self.project_root.clone())
                        {
                            let p1 = parent.clone();
                            let p2 = parent;
                            rows.push(popup_item(
                                "新建文件…",
                                "",
                                false,
                                cx.listener(move |this, _, window, cx| {
                                    this.open_new_entry_modal(p1.clone(), false, window, cx);
                                    cx.notify();
                                }),
                            ));
                            rows.push(popup_item(
                                "新建文件夹…",
                                "",
                                false,
                                cx.listener(move |this, _, window, cx| {
                                    this.open_new_entry_modal(p2.clone(), true, window, cx);
                                    cx.notify();
                                }),
                            ));
                            rows.push(popup_sep());
                        }
                        rows.push(popup_item(
                            "打开新项目…",
                            "Ctrl+N",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                this.pick_folder_dialog(true, cx);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "打开文件夹…",
                            "Ctrl+O",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                this.pick_folder_dialog(false, cx);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "快速打开文件…",
                            "Ctrl+P",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.open_quick_open_modal(window, cx);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "打开文件…",
                            "Ctrl+Shift+O",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                this.pick_file_dialog(cx);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_sep());
                        rows.push(popup_item(
                            "保存",
                            "Ctrl+S",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                this.save_active_manual(false);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "关闭标签页",
                            "Ctrl+W",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                if let Some(id) = this.store.active_id {
                                    this.close_doc(id);
                                }
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_sep());
                        rows.push(popup_item(
                            "微指标设置…",
                            "",
                            false,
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
                        ));
                        rows.push(popup_item(
                            "关于 Rio",
                            "",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.open_modal(ModalKind::About, false, window, cx);
                                cx.notify();
                            }),
                        ));
                    }
                    "编辑" => {
                        rows.push(popup_item(
                            "撤销",
                            "Ctrl+Z",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                if let Some(id) = this.store.active_id {
                                    this.apply_editor_mutation(id, |b| {
                                        b.undo();
                                    });
                                }
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "重做",
                            "Ctrl+Shift+Z",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                if let Some(id) = this.store.active_id {
                                    this.apply_editor_mutation(id, |b| {
                                        b.redo();
                                    });
                                }
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_sep());
                        rows.push(popup_item(
                            "剪切",
                            "Ctrl+X",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                if let Some(id) = this.store.active_id {
                                    let sel = this
                                        .store
                                        .active()
                                        .and_then(|d| d.text_buffer())
                                        .map(|b| b.selected_text())
                                        .unwrap_or_default();
                                    if !sel.is_empty() {
                                        cx.write_to_clipboard(ClipboardItem::new_string(sel));
                                        this.apply_editor_mutation(id, |b| b.replace_selection(""));
                                    }
                                }
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "复制",
                            "Ctrl+C",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                if let Some(sel) = this
                                    .store
                                    .active()
                                    .and_then(|d| d.text_buffer())
                                    .map(|b| b.selected_text())
                                    .filter(|s| !s.is_empty())
                                {
                                    cx.write_to_clipboard(ClipboardItem::new_string(sel));
                                }
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "粘贴",
                            "Ctrl+V",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text())
                                {
                                    if this.focus_region == FocusRegion::Terminal {
                                        if let Some(&tid) = this.console_layout.current() {
                                            if let Some(t) = this.terminals.get_mut(&tid) {
                                                t.paste_text(&text);
                                            }
                                        }
                                    } else if let Some(id) = this.store.active_id {
                                        let norm = text.replace("\r\n", "\n");
                                        this.apply_editor_mutation(id, |b| {
                                            b.replace_selection(&norm)
                                        });
                                    }
                                }
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "全选",
                            "Ctrl+A",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                if let Some(buf) =
                                    this.store.active_mut().and_then(|d| d.text_buffer_mut())
                                {
                                    buf.select_all();
                                }
                                cx.notify();
                            }),
                        ));
                    }
                    "查找" => {
                        rows.push(popup_item(
                            "在文件中查找",
                            "Ctrl+F",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.close_popups();
                                this.reclaim_focus(window, cx);
                                this.open_find_bar(false);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "在文件中替换",
                            "Ctrl+H",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.close_popups();
                                this.reclaim_focus(window, cx);
                                this.open_find_bar(true);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_sep());
                        rows.push(popup_item(
                            "在项目中查找",
                            "Ctrl+Shift+F",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.close_popups();
                                this.reclaim_focus(window, cx);
                                this.open_project_search(false);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "在项目中替换",
                            "Ctrl+Shift+H",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.close_popups();
                                this.reclaim_focus(window, cx);
                                this.open_project_search(true);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_sep());
                        rows.push(popup_item(
                            "跳转到行…",
                            "Ctrl+G",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.open_goto_line_modal(window, cx);
                                cx.notify();
                            }),
                        ));
                    }
                    "显示" => {
                        rows.push(popup_item(
                            "切换侧边栏",
                            "Ctrl+B",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                if this.showing_search {
                                    this.showing_search = false;
                                } else {
                                    let mut l = this.active_sidebar_layout();
                                    l.collapsed = !l.collapsed;
                                    this.set_active_sidebar_layout(l);
                                }
                                this.sync_preview_for_active_doc();
                                this.sync_terminal_sizes();
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "切换终端面板",
                            "Ctrl+J",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                this.terminal_layout.mode =
                                    if this.terminal_layout.mode == TerminalMode::Hidden {
                                        TerminalMode::Split
                                    } else {
                                        TerminalMode::Hidden
                                    };
                                this.sync_preview_for_active_doc();
                                this.sync_terminal_sizes();
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "最大化 / 还原终端",
                            "Ctrl+Shift+J",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                this.terminal_layout.mode =
                                    if this.terminal_layout.mode == TerminalMode::Expanded {
                                        TerminalMode::Split
                                    } else {
                                        TerminalMode::Expanded
                                    };
                                this.sync_preview_for_active_doc();
                                this.sync_terminal_sizes();
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_item(
                            "切换源码 / 预览",
                            "Ctrl+Shift+V",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.close_popups();
                                this.toggle_preview_mode();
                                cx.notify();
                            }),
                        ));
                    }
                    _ => {
                        let split_label = if self.console_layout.is_split() {
                            "取消终端分屏"
                        } else {
                            "左右分屏终端"
                        };
                        rows.push(popup_item(
                            "新建终端",
                            "Ctrl+T",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.close_popups();
                                this.reclaim_focus(window, cx);
                                this.spawn_terminal(None);
                                this.focus_region = FocusRegion::Terminal;
                                this.sync_terminal_sizes();
                                cx.notify();
                            }),
                        ));
                        if cfg!(windows) {
                            if ShellLaunchSpec::has_builtin_sh() {
                                rows.push(popup_item(
                                    "新建 Linux Shell (内置 sh)",
                                    "",
                                    false,
                                    cx.listener(|this, _, window, cx| {
                                        this.close_popups();
                                        this.reclaim_focus(window, cx);
                                        this.spawn_terminal(Some(ShellChoice::BuiltinSh));
                                        this.focus_region = FocusRegion::Terminal;
                                        this.sync_terminal_sizes();
                                        cx.notify();
                                    }),
                                ));
                            }
                            if ShellLaunchSpec::has_git_bash() {
                                rows.push(popup_item(
                                    "新建 Git Bash",
                                    "",
                                    false,
                                    cx.listener(|this, _, window, cx| {
                                        this.close_popups();
                                        this.reclaim_focus(window, cx);
                                        this.spawn_terminal(Some(ShellChoice::GitBash));
                                        this.focus_region = FocusRegion::Terminal;
                                        this.sync_terminal_sizes();
                                        cx.notify();
                                    }),
                                ));
                            }
                            rows.push(popup_item(
                                "新建 PowerShell",
                                "",
                                false,
                                cx.listener(|this, _, window, cx| {
                                    this.close_popups();
                                    this.reclaim_focus(window, cx);
                                    this.spawn_terminal(Some(ShellChoice::PowerShell));
                                    this.focus_region = FocusRegion::Terminal;
                                    this.sync_terminal_sizes();
                                    cx.notify();
                                }),
                            ));
                            rows.push(popup_item(
                                "新建命令提示符 (CMD)",
                                "",
                                false,
                                cx.listener(|this, _, window, cx| {
                                    this.close_popups();
                                    this.reclaim_focus(window, cx);
                                    this.spawn_terminal(Some(ShellChoice::Cmd));
                                    this.focus_region = FocusRegion::Terminal;
                                    this.sync_terminal_sizes();
                                    cx.notify();
                                }),
                            ));
                            if ShellLaunchSpec::has_wsl() {
                                rows.push(popup_item(
                                    "新建 WSL (Linux)",
                                    "",
                                    false,
                                    cx.listener(|this, _, window, cx| {
                                        this.close_popups();
                                        this.reclaim_focus(window, cx);
                                        this.spawn_terminal(Some(ShellChoice::Wsl));
                                        this.focus_region = FocusRegion::Terminal;
                                        this.sync_terminal_sizes();
                                        cx.notify();
                                    }),
                                ));
                            }
                            rows.push(popup_sep());
                            let eff = self.default_shell.effective();
                            if ShellLaunchSpec::has_builtin_sh() {
                                rows.push(popup_item(
                                    "默认：Linux Shell (内置 sh)",
                                    if eff == ShellChoice::BuiltinSh { "✓" } else { "" },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.close_popups();
                                        this.set_default_shell(ShellChoice::BuiltinSh);
                                        cx.notify();
                                    }),
                                ));
                            }
                            if ShellLaunchSpec::has_git_bash() {
                                rows.push(popup_item(
                                    "默认：Git Bash",
                                    if eff == ShellChoice::GitBash { "✓" } else { "" },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.close_popups();
                                        this.set_default_shell(ShellChoice::GitBash);
                                        cx.notify();
                                    }),
                                ));
                            }
                            rows.push(popup_item(
                                "默认：PowerShell",
                                if eff == ShellChoice::PowerShell { "✓" } else { "" },
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.close_popups();
                                    this.set_default_shell(ShellChoice::PowerShell);
                                    cx.notify();
                                }),
                            ));
                            rows.push(popup_item(
                                "默认：命令提示符 (CMD)",
                                if eff == ShellChoice::Cmd { "✓" } else { "" },
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.close_popups();
                                    this.set_default_shell(ShellChoice::Cmd);
                                    cx.notify();
                                }),
                            ));
                            rows.push(popup_sep());
                        }
                        rows.push(popup_item(
                            split_label,
                            "Ctrl+Shift+D",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.close_popups();
                                this.reclaim_focus(window, cx);
                                this.toggle_terminal_split();
                                this.focus_region = FocusRegion::Terminal;
                                cx.notify();
                            }),
                        ));
                        if let Some(&tid) = self.console_layout.current() {
                            rows.push(popup_sep());
                            rows.push(popup_item(
                                "重命名当前终端…",
                                "",
                                false,
                                cx.listener(move |this, _, window, cx| {
                                    let cur = this
                                        .terminals
                                        .get(&tid)
                                        .and_then(|t| t.custom_name.clone())
                                        .unwrap_or_default();
                                    this.open_modal(
                                        ModalKind::RenameTerminal {
                                            term_id: tid,
                                            input: cur,
                                        },
                                        true,
                                        window,
                                        cx,
                                    );
                                    cx.notify();
                                }),
                            ));
                            rows.push(popup_item(
                                "清屏",
                                "",
                                false,
                                cx.listener(move |this, _, window, cx| {
                                    this.close_popups();
                                    this.reclaim_focus(window, cx);
                                    if let Some(t) = this.terminals.get_mut(&tid) {
                                        if t.shell_kind == ShellKind::Cmd {
                                            t.write_input(b"cls\r");
                                        } else {
                                            t.write_input(b"\x0c");
                                        }
                                    }
                                    this.focus_region = FocusRegion::Terminal;
                                    cx.notify();
                                }),
                            ));
                            rows.push(popup_item(
                                "复制可见输出",
                                "Ctrl+Shift+C",
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    this.close_popups();
                                    if let Some(t) = this.terminals.get(&tid) {
                                        let text = t.copy_visible_text();
                                        if !text.is_empty() {
                                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                                            this.show_toast("已复制终端可见输出");
                                        }
                                    }
                                    cx.notify();
                                }),
                            ));
                            rows.push(popup_item(
                                "关闭当前终端",
                                "Ctrl+Shift+W",
                                true,
                                cx.listener(move |this, _, _, cx| {
                                    this.close_popups();
                                    this.close_terminal(tid, false);
                                    cx.notify();
                                }),
                            ));
                        }
                    }
                }
                (*x, TOP_BAR_H, 248.0, rows)
            }
            PopupMenu::ExplorerCreate { parent, x, y } => {
                let p1 = parent.clone();
                let p2 = parent.clone();
                let rows = vec![
                    popup_item(
                        "新建文件…",
                        "",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.open_new_entry_modal(p1.clone(), false, window, cx);
                            cx.notify();
                        }),
                    ),
                    popup_item(
                        "新建文件夹…",
                        "",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.open_new_entry_modal(p2.clone(), true, window, cx);
                            cx.notify();
                        }),
                    ),
                ];
                (*x, *y, 168.0, rows)
            }
            PopupMenu::ExplorerContext { target, x, y } => {
                let mut rows = Vec::new();
                if let Some(path) = target.clone() {
                    let is_dir = path.is_dir();
                    let create_parent = if is_dir {
                        path.clone()
                    } else {
                        path.parent().unwrap_or(&path).to_path_buf()
                    };
                    if !is_dir {
                        let p_open = path.clone();
                        rows.push(popup_item(
                            "打开",
                            "Enter",
                            false,
                            cx.listener(move |this, _, window, cx| {
                                this.close_popups();
                                this.reclaim_focus(window, cx);
                                this.open_file(p_open.clone(), true);
                                cx.notify();
                            }),
                        ));
                        rows.push(popup_sep());
                    }
                    let cp1 = create_parent.clone();
                    let cp2 = create_parent;
                    rows.push(popup_item(
                        if is_dir { "新建文件…" } else { "在同级新建文件…" },
                        "",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.open_new_entry_modal(cp1.clone(), false, window, cx);
                            cx.notify();
                        }),
                    ));
                    rows.push(popup_item(
                        if is_dir { "新建文件夹…" } else { "在同级新建文件夹…" },
                        "",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.open_new_entry_modal(cp2.clone(), true, window, cx);
                            cx.notify();
                        }),
                    ));
                    rows.push(popup_sep());
                    let p_ren = path.clone();
                    rows.push(popup_item(
                        "重命名…",
                        "F2",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.open_rename_entry_modal(p_ren.clone(), window, cx);
                            cx.notify();
                        }),
                    ));
                    let p_copy = path.clone();
                    rows.push(popup_item(
                        "复制路径",
                        "Ctrl+C",
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.close_popups();
                            let text = p_copy.to_string_lossy().into_owned();
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                            this.marked_copied_path = Some(p_copy.clone());
                            this.show_toast("已复制路径（在终端按 Ctrl+V 自动转义粘贴）");
                            cx.notify();
                        }),
                    ));
                    let p_rev = path.clone();
                    rows.push(popup_item(
                        "在文件资源管理器中显示",
                        "",
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.close_popups();
                            let _ = reveal_in_file_manager(&p_rev);
                            cx.notify();
                        }),
                    ));
                    if !is_dir {
                        let p_ext = path.clone();
                        rows.push(popup_item(
                            "用默认应用打开",
                            "",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.close_popups();
                                if let Err(e) = open_with_default_app(&p_ext) {
                                    this.show_toast(format!("打开失败：{e}"));
                                }
                                cx.notify();
                            }),
                        ));
                    }
                    rows.push(popup_sep());
                    rows.push(popup_item(
                        "移到回收站",
                        "Delete",
                        true,
                        cx.listener(move |this, _, window, cx| {
                            this.open_modal(
                                ModalKind::ConfirmDelete { path: path.clone() },
                                false,
                                window,
                                cx,
                            );
                            cx.notify();
                        }),
                    ));
                } else if let Some(root) = self.project_root.clone() {
                    let r1 = root.clone();
                    let r2 = root.clone();
                    let r3 = root;
                    rows.push(popup_item(
                        "新建文件…",
                        "",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.open_new_entry_modal(r1.clone(), false, window, cx);
                            cx.notify();
                        }),
                    ));
                    rows.push(popup_item(
                        "新建文件夹…",
                        "",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.open_new_entry_modal(r2.clone(), true, window, cx);
                            cx.notify();
                        }),
                    ));
                    rows.push(popup_sep());
                    rows.push(popup_item(
                        "刷新目录",
                        "",
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.close_popups();
                            this.tree.refresh_expanded();
                            this.refresh_all_git();
                            cx.notify();
                        }),
                    ));
                    rows.push(popup_item(
                        "在文件资源管理器中显示",
                        "",
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.close_popups();
                            let _ = reveal_in_file_manager(&r3);
                            cx.notify();
                        }),
                    ));
                }
                (*x, *y, 226.0, rows)
            }
            PopupMenu::TerminalTabContext { term_id, x, y } => {
                let tid = *term_id;
                let split_label = if self.console_layout.is_split() {
                    "取消终端分屏"
                } else {
                    "左右分屏终端"
                };
                let mut rows = vec![
                    popup_item(
                        "重命名终端…",
                        "",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            let cur = this
                                .terminals
                                .get(&tid)
                                .and_then(|t| t.custom_name.clone())
                                .unwrap_or_default();
                            this.open_modal(
                                ModalKind::RenameTerminal {
                                    term_id: tid,
                                    input: cur,
                                },
                                true,
                                window,
                                cx,
                            );
                            cx.notify();
                        }),
                    ),
                    popup_item(
                        "新建终端",
                        "Ctrl+T",
                        false,
                        cx.listener(|this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.spawn_terminal(None);
                            this.focus_region = FocusRegion::Terminal;
                            this.sync_terminal_sizes();
                            cx.notify();
                        }),
                    ),
                ];
                if cfg!(windows) {
                    if ShellLaunchSpec::has_builtin_sh() {
                        rows.push(popup_item(
                            "新建 Linux Shell (sh)",
                            "",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.close_popups();
                                this.reclaim_focus(window, cx);
                                this.spawn_terminal(Some(ShellChoice::BuiltinSh));
                                this.focus_region = FocusRegion::Terminal;
                                this.sync_terminal_sizes();
                                cx.notify();
                            }),
                        ));
                    }
                    rows.push(popup_item(
                        "新建 PowerShell",
                        "",
                        false,
                        cx.listener(|this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.spawn_terminal(Some(ShellChoice::PowerShell));
                            this.focus_region = FocusRegion::Terminal;
                            this.sync_terminal_sizes();
                            cx.notify();
                        }),
                    ));
                    rows.push(popup_item(
                        "新建命令提示符 (CMD)",
                        "",
                        false,
                        cx.listener(|this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.spawn_terminal(Some(ShellChoice::Cmd));
                            this.focus_region = FocusRegion::Terminal;
                            this.sync_terminal_sizes();
                            cx.notify();
                        }),
                    ));
                }
                rows.push(popup_item(
                    split_label,
                    "Ctrl+Shift+D",
                    false,
                    cx.listener(|this, _, window, cx| {
                        this.close_popups();
                        this.reclaim_focus(window, cx);
                        this.toggle_terminal_split();
                        this.focus_region = FocusRegion::Terminal;
                        cx.notify();
                    }),
                ));
                rows.push(popup_sep());
                rows.push(popup_item(
                    "关闭终端",
                    "",
                    true,
                    cx.listener(move |this, _, _, cx| {
                        this.close_popups();
                        this.close_terminal(tid, false);
                        cx.notify();
                    }),
                ));
                (*x, *y, 218.0, rows)
            }
            PopupMenu::TerminalBodyContext { term_id, x, y } => {
                let tid = *term_id;
                let split_label = if self.console_layout.is_split() {
                    "取消终端分屏"
                } else {
                    "左右分屏终端"
                };
                let rows = vec![
                    popup_item(
                        "复制可见输出",
                        "Ctrl+Shift+C",
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.close_popups();
                            if let Some(t) = this.terminals.get(&tid) {
                                let text = t.copy_visible_text();
                                if !text.is_empty() {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                                    this.show_toast("已复制终端可见输出");
                                }
                            }
                            cx.notify();
                        }),
                    ),
                    popup_item(
                        "粘贴",
                        "Ctrl+V",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                                if let Some(t) = this.terminals.get_mut(&tid) {
                                    t.paste_text(&text);
                                }
                            }
                            this.focus_region = FocusRegion::Terminal;
                            cx.notify();
                        }),
                    ),
                    popup_item(
                        "清屏",
                        "",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            if let Some(t) = this.terminals.get_mut(&tid) {
                                if t.shell_kind == ShellKind::Cmd {
                                    t.write_input(b"cls\r");
                                } else {
                                    t.write_input(b"\x0c");
                                }
                            }
                            this.focus_region = FocusRegion::Terminal;
                            cx.notify();
                        }),
                    ),
                    popup_sep(),
                    popup_item(
                        split_label,
                        "Ctrl+Shift+D",
                        false,
                        cx.listener(|this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.toggle_terminal_split();
                            this.focus_region = FocusRegion::Terminal;
                            cx.notify();
                        }),
                    ),
                    popup_item(
                        "重命名终端…",
                        "",
                        false,
                        cx.listener(move |this, _, window, cx| {
                            let cur = this
                                .terminals
                                .get(&tid)
                                .and_then(|t| t.custom_name.clone())
                                .unwrap_or_default();
                            this.open_modal(
                                ModalKind::RenameTerminal {
                                    term_id: tid,
                                    input: cur,
                                },
                                true,
                                window,
                                cx,
                            );
                            cx.notify();
                        }),
                    ),
                    popup_item(
                        "新建终端",
                        "Ctrl+T",
                        false,
                        cx.listener(|this, _, window, cx| {
                            this.close_popups();
                            this.reclaim_focus(window, cx);
                            this.spawn_terminal(None);
                            this.focus_region = FocusRegion::Terminal;
                            this.sync_terminal_sizes();
                            cx.notify();
                        }),
                    ),
                ];
                (*x, *y, 218.0, rows)
            }
        };

        let approx_h = (items.len() as f32 * 26.0 + 16.0).min(480.0);
        let left = raw_x.clamp(6.0, (self.window_size.0 - menu_w - 8.0).max(6.0));
        let top = raw_y.clamp(TOP_BAR_H, (self.window_size.1 - approx_h - 8.0).max(TOP_BAR_H));

        let mut panel = div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(menu_w))
            .py(px(4.0))
            .rounded(px(7.0))
            .bg(rgb(colors::BAR))
            .border_1()
            .border_color(rgb(colors::BORDER))
            .flex()
            .flex_col()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                }),
            );

        for row in items.drain(..) {
            panel = panel.child(row);
        }

        div()
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_popups();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.close_popups();
                    cx.notify();
                }),
            )
            .child(panel)
    }
}
