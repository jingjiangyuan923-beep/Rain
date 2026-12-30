//! Modal dialog cards: Quick Open palette (with mouse-wheel & keyboard scrolling),
//! Go to Line, About, Stocks, New/Rename entry, and destructive action confirmations.

use crate::core::path_util::format_breadcrumb;
use crate::core::scroll::{scroll_row_delta, ScrollSurface};
use crate::core::theme::{colors, file_style, font_size, radius, space};
use crate::editor::document::DocumentBody;
use crate::ui::icons::{icon, rio_badge_image, Icon};
use crate::ui::state::ModalKind;
use crate::ui::widgets::{mini_action_btn, modal_input_box};
use crate::ui::workspace::{gpui_wheel_delta, RioWorkspace};
use gpui::{
    div, img, prelude::*, px, rgb, rgba, Context, Div, FontWeight, MouseButton, ScrollEvent,
    SharedString,
};

const QUICK_OPEN_VISIBLE_ROWS: usize = 10;
const QUICK_OPEN_ROW_H: f32 = 28.0;

impl RioWorkspace {
    pub(in crate::ui) fn render_modal(&self, modal: &ModalKind, cx: &mut Context<Self>) -> Div {
        let card_w = if matches!(modal, ModalKind::QuickOpen { .. }) {
            540.0
        } else {
            430.0
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(space::XL))
            .w(px(card_w))
            .p(px(space::HUGE))
            .rounded(px(radius::XL))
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
                card = self.populate_quick_open_card(card, input, *selected, cx);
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
                    .child(modal_input_box(
                        input,
                        "例如 42 或 42:10",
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
            ModalKind::About => {
                card = card
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(space::XL))
                            .child(
                                img(rio_badge_image())
                                    .size(px(38.0))
                                    .rounded(px(radius::XL)),
                            )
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
                            .child(
                                "RainIDE Windows 11 原生版 · Rust + GPUI + Tree-sitter + ConPTY",
                            ),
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
                            .child(
                                "输入最多 3 个股票代码，空格或逗号分隔（如 600519 00700 AAPL），留空关闭：",
                            ),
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
                            .child(if *is_folder {
                                "新建文件夹"
                            } else {
                                "新建文件"
                            }),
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
            ModalKind::ConfirmCloseTerminal { ids } => {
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
                            .child(format!("将结束 {} 个终端会话及其子进程。", ids.len())),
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
                .gap(px(space::MD))
                .child(mini_action_btn(
                    "modal-cancel",
                    "取消 (Esc)",
                    cx.listener(|this, _, _, cx| {
                        this.dismiss_modal();
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .id("modal-ok")
                        .px(px(space::XL))
                        .py(px(space::SM))
                        .rounded(px(radius::MD))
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
                    this.dismiss_modal();
                    cx.notify();
                }),
            )
            .child(card)
    }

    fn populate_quick_open_card(
        &self,
        card: Div,
        input: &str,
        selected: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let matches = self.quick_open_matches(input);
        let match_count = matches.len();
        let active_idx = if match_count == 0 {
            0
        } else {
            selected.min(match_count - 1)
        };
        let window_start = if active_idx >= QUICK_OPEN_VISIBLE_ROWS {
            (active_idx + 1 - QUICK_OPEN_VISIBLE_ROWS)
                .min(match_count.saturating_sub(QUICK_OPEN_VISIBLE_ROWS))
        } else {
            0
        };

        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(space::XXS))
            .max_h(px(300.0))
            .overflow_hidden()
            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                if match_count == 0 {
                    return;
                }
                let rows = scroll_row_delta(gpui_wheel_delta(ev.delta), QUICK_OPEN_ROW_H);
                let delta = this.wheel.rows(ScrollSurface::QuickOpen, rows);
                if delta == 0 {
                    return;
                }
                if let Some(ModalKind::QuickOpen { selected: sel, .. }) = this.modal.as_mut() {
                    let cur = (*sel).min(match_count - 1) as isize;
                    *sel = (cur + delta).clamp(0, match_count as isize - 1) as usize;
                    cx.notify();
                }
            }));

        if self.project_root.is_none() {
            list = list.child(
                div()
                    .px(px(space::MD))
                    .py(px(space::LG))
                    .text_size(px(12.5))
                    .text_color(rgb(colors::DIM))
                    .child("请先打开项目文件夹 (Ctrl+O)"),
            );
        } else if matches.is_empty() {
            list = list.child(
                div()
                    .px(px(space::MD))
                    .py(px(space::LG))
                    .text_size(px(12.5))
                    .text_color(rgb(colors::DIM))
                    .child(if self.project_files.is_empty() {
                        "正在后台索引项目文件…"
                    } else {
                        "无匹配文件"
                    }),
            );
        } else {
            for (idx, (path, rel)) in matches
                .into_iter()
                .enumerate()
                .skip(window_start)
                .take(QUICK_OPEN_VISIBLE_ROWS)
            {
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
                        .gap(px(space::LG))
                        .h(px(QUICK_OPEN_ROW_H))
                        .px(px(space::LG))
                        .rounded(px(radius::LG))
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
                                this.pre_modal_focus = None;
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
                                .gap(px(space::MD))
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

        card.child(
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
                        .child(format!(
                            "{} 个文件 · ↑↓ 选择 · Enter 打开",
                            self.project_files.len()
                        )),
                ),
        )
        .child(modal_input_box(
            input,
            "输入文件名或路径片段（支持模糊匹配）…",
            self.modal_select_all,
        ))
        .child(list)
    }
}
