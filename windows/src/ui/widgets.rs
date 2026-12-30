//! Reusable, ID-enforced GPUI UI primitives (buttons, tooltips, menus, inputs, scrollbars).
//!
//! Centralizing interactive controls here guarantees every hoverable control carries an explicit
//! `ElementId` (required by GPUI 0.3.0 to track hover state and repaint reliably).

#![cfg(feature = "ui")]

use crate::core::theme::colors;
use crate::ui::icons::{icon, Icon};
use gpui::{
    div, prelude::*, px, rgb, rgba, AnyElement, AnyView, Context, Div, ElementId, MouseButton,
    MouseDownEvent, Render, SharedString, Stateful, Window,
};

pub struct RioTooltip(pub &'static str);

impl Render for RioTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(rgb(0x282c34))
            .border_1()
            .border_color(rgb(0x3a404c))
            .text_size(px(11.5))
            .text_color(rgb(colors::FG))
            .child(self.0)
    }
}

pub fn tooltip_view(
    text: &'static str,
) -> impl Fn(&mut Window, &mut gpui::App) -> AnyView + 'static {
    move |_window, cx| cx.new(|_| RioTooltip(text)).into()
}

pub fn seg_btn(
    id: impl Into<ElementId>,
    label: &'static str,
    active: bool,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .bg(if active {
            rgb(colors::SELECTED)
        } else {
            rgb(colors::RAISED)
        })
        .hover(move |s| {
            if active {
                s.bg(rgb(colors::SELECTED))
            } else {
                s.bg(rgb(0x30343d))
            }
        })
        .text_size(px(12.0))
        .text_color(rgb(if active { colors::FG } else { colors::MUTED }))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}

pub fn icon_action_btn(
    id: impl Into<ElementId>,
    ic: Icon,
    size_px: f32,
    color: u32,
    active: bool,
    tip: &'static str,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(24.0))
        .h(px(24.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.0))
        .cursor_pointer()
        .bg(if active {
            rgb(0x252d3a)
        } else {
            rgb(colors::BAR)
        })
        .hover(|s| s.bg(rgb(colors::RAISED)))
        .tooltip(tooltip_view(tip))
        .on_mouse_down(MouseButton::Left, handler)
        .child(icon(ic, size_px, color))
}

pub fn mini_action_btn(
    id: impl Into<ElementId>,
    label: &'static str,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(7.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(colors::RAISED)))
        .text_size(px(12.0))
        .text_color(rgb(colors::MUTED))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}

pub fn popup_item(
    label: &'static str,
    shortcut: &'static str,
    danger: bool,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(SharedString::new_static(label))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .mx(px(4.0))
        .px(px(10.0))
        .h(px(26.0))
        .flex_shrink_0()
        .rounded(px(4.0))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(colors::SELECTED)))
        .on_mouse_down(MouseButton::Left, handler)
        .child(
            div()
                .text_size(px(12.5))
                .text_color(rgb(if danger { colors::WARNING } else { colors::FG }))
                .child(label),
        )
        .when(!shortcut.is_empty(), |d| {
            d.child(
                div()
                    .pl(px(16.0))
                    .text_size(px(11.5))
                    .text_color(rgb(colors::MUTED))
                    .child(shortcut),
            )
        })
        .into_any_element()
}

pub fn popup_sep() -> AnyElement {
    div()
        .h(px(1.0))
        .my(px(4.0))
        .mx(px(8.0))
        .bg(rgb(colors::BORDER))
        .into_any_element()
}

pub fn modal_input_box(value: &str, placeholder: &'static str, select_all: bool) -> Div {
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(5.0))
        .bg(rgb(colors::BG))
        .border_1()
        .border_color(rgb(colors::ACCENT))
        .text_size(px(14.0));

    if value.is_empty() {
        row = row
            .child(
                div()
                    .w(px(1.5))
                    .h(px(16.0))
                    .mr(px(2.0))
                    .bg(rgb(colors::ACCENT)),
            )
            .child(div().text_color(rgb(colors::DIM)).child(placeholder));
    } else if select_all {
        row = row.child(
            div()
                .px(px(3.0))
                .rounded(px(3.0))
                .bg(rgb(colors::TEXT_SELECTION))
                .text_color(rgb(colors::FG))
                .child(SharedString::from(value.to_string())),
        );
    } else {
        row = row
            .child(
                div()
                    .text_color(rgb(colors::FG))
                    .child(SharedString::from(value.to_string())),
            )
            .child(
                div()
                    .w(px(1.5))
                    .h(px(16.0))
                    .ml(px(1.0))
                    .bg(rgb(colors::ACCENT)),
            );
    }
    row
}

pub fn vertical_scrollbar_thumb(
    track_h: f32,
    top_offset: f32,
    visible_items: usize,
    total_items: usize,
    scroll_offset: usize,
    width_px: f32,
) -> Div {
    let ratio = (visible_items as f32 / total_items.max(1) as f32).clamp(0.08, 1.0);
    let thumb_h = (track_h * ratio).max(24.0);
    let max_scroll = total_items.saturating_sub(visible_items).max(1);
    let progress = (scroll_offset as f32 / max_scroll as f32).clamp(0.0, 1.0);
    div()
        .absolute()
        .right(px(2.0))
        .top(px(top_offset + progress * (track_h - thumb_h)))
        .w(px(width_px))
        .h(px(thumb_h))
        .rounded(px(width_px * 0.5))
        .bg(rgba(0x9ca5b444))
}
