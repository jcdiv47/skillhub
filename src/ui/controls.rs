//! The app's controls, built once on `nsh_base` with the app's look: buttons, chips, tags, a
//! checkbox, fields and a segmented control. Each takes a variant, a size and states; pages
//! never style a control themselves.

use nsh_base::{ButtonElement, Input, MenuElement, button as base_button, checkbox as base_checkbox, input, tab, tabs, theme};
use nsh_core::prelude::*;

use super::icons::{Icon, icon};
use super::theme::{self as t, Type, motion};

/// What a button means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// The one default commit of a decision area (Return's action).
    Primary,
    /// An ordinary visible action.
    Default,
    /// A quiet toolbar or inline action.
    Ghost,
    /// A destructive commit.
    Danger,
}

/// A control's size: its height, padding and text together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// 24 pt: inside rows and headers.
    Sm,
    /// 28 pt: toolbars and dialogs.
    Md,
}

impl Size {
    fn height(self) -> f32 {
        match self {
            Size::Sm => 24.0,
            Size::Md => 28.0,
        }
    }
}

/// The press feedback every control shares: a quick color change, and a slight sink unless the
/// user asked for less motion.
fn pressable(e: ButtonElement, scale: f32) -> ButtonElement {
    let e = e.transition_all().duration(motion::FAST).ease_out();
    if reduce_motion() {
        e
    } else {
        e.active(move |s| s.scale(scale))
    }
}

/// The keyboard's focus ring, outside the control.
fn ring(e: ButtonElement) -> ButtonElement {
    e.focus_visible(|s| s.outline(px(2.0)).outline_offset(px(2.0)).outline_color(move || theme().ring))
}

/// A button with a label, and an icon before it when given.
pub fn button(
    variant: Variant,
    size: Size,
    icon_name: Option<Icon>,
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let label = text(label).body().medium().number_of_lines(1);
    let b = base_button()
        .on_press(on_press)
        .flex_row()
        .items_center()
        .justify_center()
        .gap_1p5()
        .h(px(size.height()))
        .px(px(if icon_name.is_some() { 10.0 } else { 12.0 }))
        .flex_shrink_0()
        .rounded(move || theme().radius)
        .disabled_style(|s| s.opacity(0.45))
        .child(icon_name.map(|i| icon(i, 14.0)))
        .child(label);
    let b = match variant {
        Variant::Primary => b
            .bg(move || theme().primary)
            .text_color(move || theme().primary_foreground)
            .hover(|s| s.bg(t::primary_hover))
            .active(|s| s.bg(t::primary_active)),
        Variant::Default => b
            .bg(move || theme().popover)
            .border_1()
            .border_color(move || theme().border)
            .text_color(move || theme().foreground)
            .shadow_xs()
            .hover(|s| s.bg(move || theme().accent))
            .active(|s| s.bg(t::pressed)),
        Variant::Ghost => b
            .text_color(move || theme().foreground)
            .hover(|s| s.bg(move || theme().accent))
            .active(|s| s.bg(t::pressed)),
        Variant::Danger => b
            .bg(move || theme().destructive)
            .text_color(t::destructive_foreground)
            .hover(|s| s.opacity(0.92))
            .active(|s| s.opacity(0.85)),
    };
    ring(pressable(b, motion::PRESS))
}

/// A square button with only a glyph: its name is for screen readers, and shows as a tooltip.
pub fn icon_button(
    glyph: Icon,
    size: Size,
    label: &'static str,
    on_press: impl Fn() + 'static,
) -> View {
    let side = size.height();
    let b = base_button()
        .on_press(on_press)
        .accessibility_label(label)
        .size(px(side))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(move || theme().radius)
        .text_color(move || theme().muted_foreground)
        .hover(|s| s.bg(move || theme().accent).text_color(move || theme().foreground))
        .active(|s| s.bg(t::pressed))
        .disabled_style(|s| s.opacity(0.4))
        .child(icon(glyph, if side >= 28.0 { 16.0 } else { 14.0 }));
    view()
        .flex_shrink_0()
        .tooltip(super::overlay::tooltip(label))
        .child(ring(pressable(b, motion::PRESS_ICON)))
}

/// A row of a list or the sidebar: a wash under the pointer, a deeper one pressed, the accent's
/// soft fill while selected. The caller lays out its content.
pub fn row(selected: impl Fn() -> bool + Copy + 'static, on_press: impl Fn() + 'static) -> ButtonElement {
    base_button()
        .on_press(on_press)
        .selected(selected)
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .rounded(move || theme().radius)
        .transition_colors()
        .duration(motion::INSTANT)
        .ease_out()
        .hover(|s| s.bg(move || theme().accent))
        .active(|s| s.bg(t::pressed))
        .selected_style(|s| s.bg(t::primary_soft))
        .focus_visible(|s| s.outline(px(2.0)).outline_offset(px(-2.0)).outline_color(move || theme().ring))
}

/// What a link chip shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipState {
    Linked,
    Off,
    Broken,
    WillLink,
    WillUnlink,
}

/// A chip that links or unlinks a skill in one place. `label` names the place; `note` is a
/// small word after it (the project's folder, or "Broken").
pub fn link_chip(
    state: impl Fn() -> ChipState + 'static,
    label: impl Into<SharedString>,
    note: Option<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let state = computed(state);
    let state = move || state.get();
    let label: SharedString = label.into();
    let name = label.clone();
    let glyph = move |s: ChipState| match s {
        ChipState::Linked => Icon::Check,
        ChipState::Off | ChipState::WillLink => Icon::Plus,
        ChipState::WillUnlink => Icon::Minus,
        ChipState::Broken => Icon::Unlink,
    };
    let fill = move || match state() {
        ChipState::Linked | ChipState::WillLink => t::primary_soft(),
        ChipState::Broken | ChipState::WillUnlink => t::destructive_soft(),
        ChipState::Off => theme().background,
    };
    let edge = move || match state() {
        ChipState::Linked | ChipState::WillLink => theme().primary.opacity(0.35),
        ChipState::Broken | ChipState::WillUnlink => theme().destructive.opacity(0.35),
        ChipState::Off => theme().border,
    };
    let mark = move || match state() {
        ChipState::Linked | ChipState::WillLink => theme().primary,
        ChipState::Broken | ChipState::WillUnlink => theme().destructive,
        ChipState::Off => t::faint(),
    };
    let b = base_button()
        .on_press(on_press)
        .role(AccessibilityRole::Switch)
        .accessibility_label(move || {
            let what = match state() {
                ChipState::Linked => "linked",
                ChipState::Off => "not linked",
                ChipState::Broken => "broken link",
                ChipState::WillLink => "will link",
                ChipState::WillUnlink => "will unlink",
            };
            Some(SharedString::from(format!("{name}, {what}")))
        })
        .selected(move || matches!(state(), ChipState::Linked | ChipState::WillLink))
        .flex_row()
        .items_center()
        .gap_1p5()
        .h(px(28.0))
        .pl_2()
        .pr(px(10.0))
        .rounded(move || theme().radius)
        .bg(fill)
        .border_1()
        .border_color(edge)
        .hover(|s| s.opacity(0.85))
        .child(dynamic(move || icon(glyph(state()), 14.0).text_color(mark).into_element()))
        .child(
            text(label)
                .body()
                .style_with(move |s| {
                    s.font_weight(match state() {
                        ChipState::Off => FontWeight::NORMAL,
                        _ => FontWeight::MEDIUM,
                    })
                })
                .text_color(move || match state() {
                    ChipState::Off => theme().muted_foreground,
                    _ => theme().foreground,
                }),
        )
        .child(note.map(|n| text(n).caption().mono().muted()));
    ring(pressable(b, motion::PRESS))
}

/// What a tag says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Primary,
    Warning,
    Danger,
}

/// A short state beside a name: "Changed upstream", "Broken", "Local".
pub fn tag(tone: Tone, label: impl IntoReactive<SharedString>) -> impl IntoElement {
    type Paint = fn() -> AdaptiveColor;
    let (fill, fg): (Paint, Paint) = match tone {
        Tone::Neutral => (|| theme().muted, || theme().muted_foreground),
        Tone::Primary => (t::primary_soft, || theme().primary),
        Tone::Warning => (t::warning_soft, t::warning),
        Tone::Danger => (t::destructive_soft, || theme().destructive),
    };
    view()
        .h(px(20.0))
        .px_1p5()
        .justify_center()
        .rounded(t::radius_sm)
        .bg(fill)
        .flex_shrink_0()
        .child(text(label).caption().medium().text_color(fg))
}

/// A dot of a tone: an update waiting, a broken link. Never alone: a count or a word says the
/// same beside it.
pub fn dot(tone: Tone) -> View {
    view()
        .size(px(7.0))
        .rounded_full()
        .flex_shrink_0()
        .bg(move || match tone {
            Tone::Warning => t::warning(),
            Tone::Danger => theme().destructive,
            Tone::Primary => theme().primary,
            Tone::Neutral => t::faint(),
        })
}

/// A checkbox with a label and a line under it.
pub fn checkbox(
    checked: impl Fn() -> bool + 'static,
    disabled: bool,
    on_change: impl Fn(bool) + 'static,
    label: impl Into<SharedString>,
    detail: impl Into<SharedString>,
) -> impl IntoElement {
    let checked = computed(checked);
    let checked = move || checked.get();
    base_checkbox()
        .checked(checked)
        .disabled(disabled)
        .on_change(move |next: &bool| on_change(*next))
        .flex_row()
        .items_center()
        .gap_2p5()
        .w_full()
        .indicator_style(|s| {
            s.size(px(16.0))
                .items_center()
                .justify_center()
                .rounded(t::radius_sm)
                .border(px(1.5))
                .border_color(move || theme().border)
                .bg(move || theme().popover)
                .transition_colors()
                .duration(motion::INSTANT)
                .checked(|s| s.bg(move || theme().primary).border_color(move || theme().primary))
        })
        .indicator(dynamic(move || {
            if checked() {
                icon(Icon::Check, 11.0).text_color(move || theme().primary_foreground).into_element()
            } else {
                view().into_element()
            }
        }))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(move || theme().ring))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_0p5()
                .child(text(label.into()).body().medium().text_color(move || {
                    if disabled { theme().muted_foreground } else { theme().foreground }
                }))
                .child(text(detail.into()).small().muted().number_of_lines(1)),
        )
}

/// A one-line text field.
pub fn field(value: Signal<String>, placeholder: &'static str) -> Input {
    input()
        .value(move || value.get())
        .on_change(move |text: &str| value.set(text.to_owned()))
        .placeholder(placeholder)
        .placeholder_color(|| color(t::faint()))
        .caret_color(|| color(theme().primary))
        .h(px(28.0))
        .px_2()
        .body()
        .rounded(move || theme().radius)
        .bg(move || theme().popover)
        .border_1()
        .border_color(move || theme().input)
        .text_color(move || theme().foreground)
        .transition_colors()
        .duration(motion::INSTANT)
        .focus(|s| s.border_color(move || theme().primary))
}

/// The filter field of a list, with its glyph and shortcut.
pub fn search_field(value: Signal<String>, placeholder: &'static str, input_ref: ElementRef) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .h(px(28.0))
        .flex_row()
        .items_center()
        .gap_1p5()
        .px_2()
        .rounded(move || theme().radius)
        .bg(move || theme().muted)
        .child(icon(Icon::Search, 14.0).text_color(t::faint))
        .child(
            input()
                .value(move || value.get())
                .on_change(move |text: &str| value.set(text.to_owned()))
                .placeholder(placeholder)
                .placeholder_color(|| color(t::faint()))
                .caret_color(|| color(theme().primary))
                .label(placeholder)
                .element_ref(&input_ref)
                .flex_1()
                .min_w(px(0.0))
                .body()
                .text_color(move || theme().foreground),
        )
        .child(text(key_label("mod+f")).caption().faint())
}

/// A segmented control: one selection sliding between its choices.
pub fn segmented<T: Copy + PartialEq + 'static>(
    selected: impl Fn() -> T + Copy + 'static,
    choices: Vec<(T, SharedString, Option<SharedString>)>,
    on_select: impl Fn(T) + Copy + 'static,
    label: &'static str,
) -> impl IntoElement {
    tabs()
        .flex_row()
        .self_start()
        .gap_0p5()
        .p_0p5()
        .rounded(t::radius_lg)
        .bg(move || theme().muted)
        .accessibility_label(label)
        .indicator_style(|s| {
            s.top(px(2.0))
                .bottom(px(2.0))
                .rounded(move || theme().radius)
                .bg(move || theme().popover)
                .shadow_xs()
        })
        .children(choices.into_iter().map(move |(value, name, count)| {
            let on = move || selected() == value;
            tab()
                .selected(on)
                .on_press(move |_: &()| on_select(value))
                .flex_row()
                .items_center()
                .gap_1p5()
                .h(px(24.0))
                .px_3()
                .rounded(move || theme().radius)
                .transition_colors()
                .duration(motion::INSTANT)
                .child(
                    text(name)
                        .body()
                        .style_with(move |s| s.font_weight(if on() { FontWeight::MEDIUM } else { FontWeight::NORMAL }))
                        .text_color(move || if on() { theme().foreground } else { theme().muted_foreground }),
                )
                .child(count.map(|c| text(c).caption().faint().tabular_nums()))
        }))
}

/// A row of tabs over a document, one per file: the folders a path is in quieter than its
/// name, cut in the middle when the row runs out of room, and one underline sliding to the
/// file shown.
pub fn path_tabs(
    selected: impl Fn() -> String + Copy + 'static,
    paths: Vec<String>,
    on_select: impl Fn(&str) + Copy + 'static,
    label: &'static str,
) -> impl IntoElement {
    tabs()
        .flex_row()
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .gap_5()
        .accessibility_label(label)
        .indicator_style(|s| s.bottom(px(-1.0)).h(px(2.0)).bg(move || theme().foreground))
        .children(paths.into_iter().map(move |path| {
            let (dir, name) = super::super::core::files::split_path(&path);
            let (dir, name) = (SharedString::from(dir.to_owned()), SharedString::from(name.to_owned()));
            let p2 = path.clone();
            let on = computed(move || selected() == p2);
            let on = move || on.get();
            tab()
                .selected(on)
                .on_press(move |_: &()| on_select(&path))
                .accessibility_label(SharedString::from(format!("{dir}{name}")))
                .flex_row()
                .items_center()
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .h(px(34.0))
                .transition_colors()
                .duration(motion::INSTANT)
                .focus_visible(|s| s.outline(px(2.0)).outline_offset(px(-2.0)).outline_color(move || theme().ring))
                .child((!dir.is_empty()).then(|| {
                    text(dir)
                        .small()
                        .mono()
                        .faint()
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Middle)
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                }))
                .child(
                    text(name)
                        .small()
                        .mono()
                        .flex_shrink_0()
                        .style_with(move |s| s.font_weight(if on() { FontWeight::MEDIUM } else { FontWeight::NORMAL }))
                        .text_color(move || if on() { theme().foreground } else { theme().muted_foreground }),
                )
        }))
}

/// A quiet button that opens a menu: an optional glyph, its label and a chevron, washed while
/// the menu is open. Put it in [`dropdown`]'s trigger.
pub fn menu_trigger(glyph: Option<Icon>, label: impl Into<SharedString>, open: Signal<bool>) -> View {
    let label: SharedString = label.into();
    view()
        .flex_row()
        .items_center()
        .gap_1p5()
        .h(px(26.0))
        .pl(px(if glyph.is_some() { 6.0 } else { 8.0 }))
        .pr(px(6.0))
        .flex_shrink_0()
        .rounded(move || theme().radius)
        .text_color(move || theme().muted_foreground)
        .bg(move || if open.get() { theme().accent } else { theme().accent.opacity(0.0) })
        .transition_colors()
        .duration(motion::INSTANT)
        .ease_out()
        .hover(|s| s.bg(move || theme().accent).text_color(move || theme().foreground))
        .role(AccessibilityRole::Button)
        .label(label.clone())
        .child(glyph.map(|g| icon(g, 14.0)))
        .child(text(label).body())
        .child(icon(Icon::ChevronDown, 12.0))
}

/// A menu on its trigger, the app's popup look and motion; `width` fixes its width (a file
/// picker), else it fits its items. Add the items with `.child(..)`.
pub fn dropdown(open: Signal<bool>, width: Option<f32>, trigger: impl IntoElement) -> MenuElement {
    nsh_base::menu()
        .open(move || Some(open.get()))
        .on_open_change(move |e: &nsh_base::MenuEvent| {
            if let nsh_base::MenuEvent::OpenChange(next, _) = e {
                open.set(*next);
            }
        })
        .offset(px(4.0))
        .align(Align::End)
        .popup_style(move |s| {
            let s = super::overlay::popup_motion(s);
            match width {
                Some(w) => s.w(px(w)),
                None => s,
            }
        })
        .popup_starting_style(super::overlay::popup_starting)
        .popup_ending_style(super::overlay::popup_ending)
        .trigger(trigger)
}

/// A quiet button with a menu of choices for it on its right: "Edit in Zed" and the editors.
/// `menu` adds the menu's items.
pub fn split_button(
    glyph: Icon,
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
    menu_label: &'static str,
    menu: impl FnOnce(MenuElement) -> MenuElement,
) -> View {
    let open = signal(false);
    let main = base_button()
        .on_press(on_press)
        .flex_row()
        .items_center()
        .gap_1p5()
        .pl_2()
        .pr(px(8.0))
        .rounded_l(move || theme().radius)
        .text_color(move || theme().muted_foreground)
        .hover(|s| s.bg(move || theme().accent).text_color(move || theme().foreground))
        .active(|s| s.bg(t::pressed))
        .child(icon(glyph, 13.0))
        .child(text(label).small().medium());
    let chevron = view()
        .w(px(22.0))
        .h_full()
        .items_center()
        .justify_center()
        .rounded_r(move || theme().radius)
        .text_color(move || theme().muted_foreground)
        .bg(move || if open.get() { theme().accent } else { theme().accent.opacity(0.0) })
        .hover(|s| s.bg(move || theme().accent).text_color(move || theme().foreground))
        .role(AccessibilityRole::Button)
        .label(menu_label)
        .child(icon(Icon::ChevronDown, 12.0));
    view()
        .flex_row()
        .items_stretch()
        .h(px(26.0))
        .flex_shrink_0()
        .rounded(move || theme().radius)
        .bg(move || theme().muted)
        .child(ring(pressable(main, motion::PRESS)))
        .child(view().w(px(1.0)).bg(move || theme().border))
        .child(menu(dropdown(open, None, chevron)))
}
