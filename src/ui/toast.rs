//! A message at the bottom of the window for results that aren't visible where they happened
//! (an install finished, a command failed). One at a time; it leaves by itself.

use std::time::Duration;

use nsh_base::theme;
use nsh_core::prelude::*;

use super::controls::Tone;
use super::icons::{Icon, icon};
use super::theme::{self as t, Type, motion};

#[derive(Clone, Debug, Default, PartialEq)]
struct Notice {
    id: u64,
    text: SharedString,
    tone: Option<Tone>,
}

fn notice() -> Signal<Notice> {
    global::<Notice>()
}

/// Shows `text` for a few seconds (errors longer).
pub fn notify(text: impl Into<SharedString>, tone: Tone) {
    let id = notice().get_untracked().id + 1;
    notice().set(Notice {
        id,
        text: text.into(),
        tone: Some(tone),
    });
    let secs = if tone == Tone::Danger { 8 } else { 4 };
    set_timeout(Duration::from_secs(secs), move || dismiss(id));
}

fn dismiss(id: u64) {
    if notice().get_untracked().id == id {
        notice().update(|n| n.tone = None);
    }
}

/// Where notices show: at the bottom of the window, above everything else.
pub fn toast_host() -> impl IntoElement {
    let shown = move || notice().with(|n| n.tone.is_some());
    let tone = move || notice().with(|n| n.tone.unwrap_or(Tone::Neutral));
    view()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(20.0))
        .items_center()
        .pointer_events(PointerEvents::BoxNone)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .max_w(px(560.0))
                .pl_3()
                .pr_1()
                .py_1()
                .rounded(t::radius_lg)
                .bg(move || theme().foreground)
                .shadow_lg()
                .role(AccessibilityRole::Alert)
                // Faded out it stays in the tree; screen readers mustn't find a stale message.
                .accessibility_elements_hidden(move || !shown())
                .transition_all()
                .duration(motion::BASE)
                .ease_out()
                .style_with(move |s| {
                    if shown() {
                        s.opacity(1.0).translate_y(px(0.0))
                    } else if reduce_motion() {
                        s.opacity(0.0).pointer_events(PointerEvents::None)
                    } else {
                        s.opacity(0.0).translate_y(px(8.0)).pointer_events(PointerEvents::None)
                    }
                })
                .child(dynamic(move || {
                    let (glyph, color): (Icon, fn() -> AdaptiveColor) = match tone() {
                        Tone::Danger => (Icon::Alert, || theme().destructive),
                        Tone::Warning => (Icon::Alert, t::warning),
                        _ => (Icon::Check, || theme().primary),
                    };
                    icon(glyph, 14.0).text_color(color).into_element()
                }))
                .child(
                    text(move || notice().with(|n| n.text.clone()))
                        .body()
                        .flex_shrink(1.0)
                        .text_color(move || theme().background),
                )
                .child(
                    nsh_base::button()
                        .accessibility_label("Dismiss")
                        .on_press(move || dismiss(notice().get_untracked().id))
                        .size(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded(move || theme().radius)
                        .text_color(move || theme().background)
                        .opacity(0.7)
                        .hover(|s| s.opacity(1.0))
                        .child(icon(Icon::X, 12.0)),
                ),
        )
}
