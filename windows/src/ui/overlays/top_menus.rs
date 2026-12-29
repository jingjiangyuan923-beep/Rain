//! Top menu bar dropdown builders (`文件`, `编辑`, `查找`, `显示`, `终端`).

use crate::core::layout::TerminalMode;
use crate::core::path_util::ShellKind;
use crate::terminal::env::{ShellChoice, ShellLaunchSpec};
use crate::ui::state::{FocusRegion, ModalKind};
use crate::ui::widgets::{popup_item, popup_sep};
use crate::ui::workspace::RioWorkspace;
use gpui::{AnyElement, ClipboardItem, Context};

impl RioWorkspace {
    pub(super) fn build_top_menu_items(
        &self,
        name: &'static str,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        match name {
            "文件" => self.build_file_menu(cx),
            "编辑" => self.build_edit_menu(cx),
            "查找" => self.build_search_menu(cx),
            "显示" => self.build_view_menu(cx),
            _ => self.build_terminal_menu(cx),
        }
    }

    fn build_file_menu(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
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
        rows
    }

    fn build_edit_menu(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            popup_item(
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
            ),
            popup_item(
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
            ),
            popup_sep(),
            popup_item(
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
            ),
            popup_item(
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
            ),
            popup_item(
                "粘贴",
                "Ctrl+V",
                false,
                cx.listener(|this, _, _, cx| {
                    this.close_popups();
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        if this.focus_region == FocusRegion::Terminal {
                            if let Some(&tid) = this.console_layout.current() {
                                if let Some(t) = this.terminals.get_mut(&tid) {
                                    t.paste_text(&text);
                                }
                            }
                        } else if let Some(id) = this.store.active_id {
                            let norm = text.replace("\r\n", "\n");
                            this.apply_editor_mutation(id, |b| b.replace_selection(&norm));
                        }
                    }
                    cx.notify();
                }),
            ),
            popup_item(
                "全选",
                "Ctrl+A",
                false,
                cx.listener(|this, _, _, cx| {
                    this.close_popups();
                    if let Some(buf) = this.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        buf.select_all();
                    }
                    cx.notify();
                }),
            ),
        ]
    }

    fn build_search_menu(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            popup_item(
                "在文件中查找",
                "Ctrl+F",
                false,
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.open_find_bar(false);
                    cx.notify();
                }),
            ),
            popup_item(
                "在文件中替换",
                "Ctrl+H",
                false,
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.open_find_bar(true);
                    cx.notify();
                }),
            ),
            popup_sep(),
            popup_item(
                "在项目中查找",
                "Ctrl+Shift+F",
                false,
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.open_project_search(false);
                    cx.notify();
                }),
            ),
            popup_item(
                "在项目中替换",
                "Ctrl+Shift+H",
                false,
                cx.listener(|this, _, window, cx| {
                    this.close_popups();
                    this.reclaim_focus(window, cx);
                    this.open_project_search(true);
                    cx.notify();
                }),
            ),
            popup_sep(),
            popup_item(
                "跳转到行…",
                "Ctrl+G",
                false,
                cx.listener(|this, _, window, cx| {
                    this.open_goto_line_modal(window, cx);
                    cx.notify();
                }),
            ),
        ]
    }

    fn build_view_menu(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            popup_item(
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
            ),
            popup_item(
                "切换终端面板",
                "Ctrl+J",
                false,
                cx.listener(|this, _, _, cx| {
                    this.close_popups();
                    this.terminal_layout.mode = if this.terminal_layout.mode == TerminalMode::Hidden
                    {
                        TerminalMode::Split
                    } else {
                        TerminalMode::Hidden
                    };
                    this.sync_preview_for_active_doc();
                    this.sync_terminal_sizes();
                    cx.notify();
                }),
            ),
            popup_item(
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
            ),
            popup_item(
                "切换源码 / 预览",
                "Ctrl+Shift+V",
                false,
                cx.listener(|this, _, _, cx| {
                    this.close_popups();
                    this.toggle_preview_mode();
                    cx.notify();
                }),
            ),
        ]
    }

    fn build_terminal_menu(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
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
                    if eff == ShellChoice::BuiltinSh {
                        "✓"
                    } else {
                        ""
                    },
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
                    if eff == ShellChoice::GitBash {
                        "✓"
                    } else {
                        ""
                    },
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
                if eff == ShellChoice::PowerShell {
                    "✓"
                } else {
                    ""
                },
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
        rows
    }
}
