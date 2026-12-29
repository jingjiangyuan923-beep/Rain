//! Context popup menus for Explorer tree and Terminal tabs/panes, plus the viewport-clamped
//! floating popup menu container.

use crate::core::path_util::ShellKind;
use crate::core::theme::colors;
use crate::platform::{open_with_default_app, reveal_in_file_manager};
use crate::terminal::env::{ShellChoice, ShellLaunchSpec};
use crate::ui::state::{FocusRegion, ModalKind, PopupMenu, TOP_BAR_H};
use crate::ui::widgets::{popup_item, popup_sep};
use crate::ui::workspace::RioWorkspace;
use gpui::{div, prelude::*, px, rgb, AnyElement, ClipboardItem, Context, Div, MouseButton};
use std::path::PathBuf;

impl RioWorkspace {
    pub(in crate::ui) fn render_popup_menu(&self, menu: &PopupMenu, cx: &mut Context<Self>) -> Div {
        let (raw_x, raw_y, menu_w, mut items): (f32, f32, f32, Vec<AnyElement>) = match menu {
            PopupMenu::TopMenu { name, x } => {
                (*x, TOP_BAR_H, 248.0, self.build_top_menu_items(name, cx))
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
            PopupMenu::ExplorerContext { target, x, y } => (
                *x,
                *y,
                226.0,
                self.build_explorer_context_items(target.clone(), cx),
            ),
            PopupMenu::TerminalTabContext { term_id, x, y } => (
                *x,
                *y,
                218.0,
                self.build_terminal_tab_context_items(*term_id, cx),
            ),
            PopupMenu::TerminalBodyContext { term_id, x, y } => (
                *x,
                *y,
                218.0,
                self.build_terminal_body_context_items(*term_id, cx),
            ),
        };

        let approx_h = (items.len() as f32 * 26.0 + 16.0).min(480.0);
        let left = raw_x.clamp(6.0, (self.window_size.0 - menu_w - 8.0).max(6.0));
        let top = raw_y.clamp(
            TOP_BAR_H,
            (self.window_size.1 - approx_h - 8.0).max(TOP_BAR_H),
        );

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

    fn build_explorer_context_items(
        &self,
        target: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        if let Some(path) = target {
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
                if is_dir {
                    "新建文件…"
                } else {
                    "在同级新建文件…"
                },
                "",
                false,
                cx.listener(move |this, _, window, cx| {
                    this.open_new_entry_modal(cp1.clone(), false, window, cx);
                    cx.notify();
                }),
            ));
            rows.push(popup_item(
                if is_dir {
                    "新建文件夹…"
                } else {
                    "在同级新建文件夹…"
                },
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
                    reveal_in_file_manager(&p_rev);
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
                    reveal_in_file_manager(&r3);
                    cx.notify();
                }),
            ));
        }
        rows
    }

    fn build_terminal_tab_context_items(
        &self,
        tid: u64,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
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
        rows
    }

    fn build_terminal_body_context_items(
        &self,
        tid: u64,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let split_label = if self.console_layout.is_split() {
            "取消终端分屏"
        } else {
            "左右分屏终端"
        };
        vec![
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
        ]
    }
}
