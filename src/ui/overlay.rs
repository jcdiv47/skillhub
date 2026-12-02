//! What floats: tooltips, menus and dialogs share one surface, the popover's.

use nsh_base::{MenuItemElement, TooltipElement, dialog, menu_item as base_menu_item, menu_separator, theme, tooltip as base_tooltip};
use nsh_core::{element::StyleRefinement, prelude::*};

use super::icons::{Icon, icon};
use super::theme::{self as t, Type, motion};

/// The surface of every popup: the popover's color, a hairline, the theme's radius, one shadow.
pub fn popup(s: StyleRefinement) -> StyleRefinement {
    s.min_w(px(200.0))
        .p_1()
        .gap(px(1.0))
        .rounded(t::radius_lg)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().popover)
        .shadow_lg()
}

/// A popup's first frame: it grows out of its trigger.
pub fn popup_starting(s: StyleRefinement) -> StyleRefinement {
    if reduce_motion() {
        s
    } else {
        s.opacity(0.0).scale(0.97).translate_y(px(-4.0))
    }
}

/// A popup leaving: faster, no overshoot.
pub fn popup_ending(s: StyleRefinement) -> StyleRefinement {
    if reduce_motion() {
        s
    } else {
        s.opacity(0.0).scale(0.98)
    }
}

/// A popup's transition between its first frame and its place.
pub fn popup_motion(s: StyleRefinement) -> StyleRefinement {
    popup(s).transition_all().duration(motion::FAST).ease_out()
}

/// A tooltip saying `label`.
pub fn tooltip(label: &'static str) -> TooltipElement {
    base_tooltip()
        .placement(Placement::Bottom)
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().foreground)
        .child(text(label).small().text_color(move || theme().background))
}

/// A menu item: an optional check, its label, its shortcut.
pub fn menu_item(
    label: impl Into<SharedString>,
    shortcut: Option<&'static str>,
    checked: bool,
    on_select: impl Fn() + 'static,
) -> MenuItemElement {
    base_menu_item()
        .on_select(on_select)
        .flex_row()
        .items_center()
        .gap_2()
        .h(px(28.0))
        .px_2()
        .rounded(move || theme().radius)
        .text_color(move || theme().foreground)
        .hover(|s| s.bg(move || theme().primary).text_color(move || theme().primary_foreground))
        .focus(|s| s.bg(move || theme().primary).text_color(move || theme().primary_foreground))
        .child(
            view()
                .w(px(14.0))
                .items_center()
                .child(checked.then(|| icon(Icon::Check, 12.0))),
        )
        .child(text(label.into()).body().flex_1())
        .child(shortcut.map(|k| text(key_label(k)).small().opacity(0.6)))
}

/// A menu item that destroys something ("Move to Trash…"): the destructive color, filled with
/// it under the pointer and the keyboard. Put it last, after a separator.
pub fn danger_menu_item(label: impl Into<SharedString>, on_select: impl Fn() + 'static) -> MenuItemElement {
    base_menu_item()
        .on_select(on_select)
        .flex_row()
        .items_center()
        .gap_2()
        .h(px(28.0))
        .px_2()
        .rounded(move || theme().radius)
        .text_color(move || theme().destructive)
        .hover(|s| s.bg(move || theme().destructive).text_color(t::destructive_foreground))
        .focus(|s| s.bg(move || theme().destructive).text_color(t::destructive_foreground))
        .child(view().w(px(14.0)).items_center().child(icon(Icon::Trash, 13.0)))
        .child(text(label.into()).body().flex_1())
}

/// A small heading over a group of a menu's items. Not an item: the keys pass over it.
pub fn menu_header(label: &'static str) -> impl IntoElement {
    view().px_2().pt_1p5().pb_1().child(text(label).caption().medium().faint())
}

/// A file of a tree in a menu: indented `depth` steps, its name cut in the middle when long.
/// The file shown is marked with the accent.
pub fn tree_item(
    label: impl Into<SharedString>,
    depth: usize,
    current: bool,
    on_select: impl Fn() + 'static,
) -> MenuItemElement {
    let label: SharedString = label.into();
    base_menu_item()
        .on_select(on_select)
        .accessibility_label(label.clone())
        .flex_row()
        .items_center()
        .gap_1p5()
        .h(px(26.0))
        .pl(px(8.0 + 14.0 * depth as f32))
        .pr_2()
        .rounded(t::radius_sm)
        .text_color(move || theme().foreground)
        .bg(move || if current { t::primary_soft() } else { theme().popover.opacity(0.0) })
        .hover(|s| s.bg(move || theme().primary).text_color(move || theme().primary_foreground))
        .focus(|s| s.bg(move || theme().primary).text_color(move || theme().primary_foreground))
        .child(icon(Icon::File, 14.0).opacity(0.7))
        .child(
            text(label)
                .body()
                .font_weight(if current { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Middle),
        )
}

/// A folder of a tree in a menu: not an item, a label over the files indented under it.
pub fn tree_folder(label: impl Into<SharedString>, depth: usize) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1p5()
        .h(px(26.0))
        .pl(px(8.0 + 14.0 * depth as f32))
        .pr_2()
        .child(icon(Icon::Folder, 14.0).faint())
        .child(
            text(label.into())
                .body()
                .muted()
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Middle),
        )
}

/// A line between groups of a menu.
pub fn separator() -> impl IntoElement {
    view()
        .py_1()
        .px_1()
        .child(menu_separator().h(px(1.0)).bg(move || theme().border))
}

/// A dialog over the window: the scrim (pressing it cancels), and a card of `width` points
/// in the middle. `content` is made each time it opens.
pub fn modal<E: IntoElement + 'static>(
    open: impl Fn() -> bool + Copy + 'static,
    title: &'static str,
    width: f32,
    on_cancel: impl Fn() + Copy + 'static,
    content: impl Fn() -> E + Copy + 'static,
) -> impl IntoElement {
    when(open, move || {
        dialog()
            .animation(if reduce_motion() { ModalAnimation::None } else { ModalAnimation::Fade })
            .label(title)
            .on_cancel(on_cancel)
            .flex_1()
            .items_center()
            .justify_center()
            .p_8()
            .child(
                view()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(t::scrim)
                    .accessibility_elements_hidden(true)
                    .on_press(on_cancel),
            )
            .child(
                view()
                    .w(px(width))
                    .rounded(px(14.0))
                    .overflow_hidden()
                    .bg(move || theme().popover)
                    .border_1()
                    .border_color(move || theme().border)
                    .shadow_2xl()
                    .text_color(move || theme().foreground)
                    .child(content()),
            )
    })
}
