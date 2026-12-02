//! Updates: the skills with a new version upstream, updating them (the same command again, in
//! the hub), and undoing an update.

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::core::updates::{self, Unchecked, Update};
use crate::shell::{BAR, ago, day};
use crate::store::{self, Page};
use crate::ui::{self, Icon, Type, Variant, icon, theme as t};

pub fn updates_page() -> impl IntoElement {
    let state = computed(store::updates);
    // The first visit checks, once the hub is read.
    effect(move || {
        let ready = store::snapshot().is_some();
        if ready && untracked(|| !state.get().checked && !state.get().checking) {
            store::check_updates();
        }
    });
    view()
        .flex_1()
        .child(page_header(
            "Updates",
            move || {
                let s = state.get();
                SharedString::from(if s.checking {
                    "Asking GitHub for new versions…".to_owned()
                } else if s.found.is_empty() {
                    match store::last_check() {
                        Some(at) => format!("Everything is up to date. Checked {}.", ago(at)),
                        None => "Not checked yet.".to_owned(),
                    }
                } else {
                    format!(
                        "{} skill{} {} a new version. Updating runs its install command again in the hub; links stay.",
                        s.found.len(),
                        if s.found.len() == 1 { "" } else { "s" },
                        if s.found.len() == 1 { "has" } else { "have" }
                    )
                })
            },
            view()
                .flex_row()
                .gap_2()
                .child(
                    ui::button(
                        Variant::Default,
                        ui::Size::Md,
                        Some(Icon::Refresh),
                        move || SharedString::from(if state.get().checking { "Checking…" } else { "Check now" }),
                        store::check_updates,
                    )
                    .disabled(move || state.get().checking),
                )
                .child(
                    ui::button(Variant::Primary, ui::Size::Md, None, "Update all", store::update_all)
                        .disabled(move || state.get().found.is_empty()),
                ),
        ))
        .child(
            scroll().flex_1().child(
                view()
                    .px_4()
                    .pt_4()
                    .pb_8()
                    .gap_1()
                    .child(dynamic(move || {
                        let s = state.get();
                        view()
                            .gap_1()
                            .children(s.found.into_iter().map(update_row))
                            .children(s.errors.into_iter().map(|e| {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .px_4()
                                    .py_2()
                                    .child(icon(Icon::Alert, 14.0).text_color(move || theme().destructive))
                                    .child(text(e).small().muted().flex_1())
                            }))
                            .into_element()
                    }))
                    .child(history_section())
                    .child(not_checked()),
            ),
        )
}

/// A page's header band: a title and a line under it, and its actions on the right.
pub fn page_header(
    title: &'static str,
    subtitle: impl IntoReactive<SharedString>,
    actions: impl IntoElement,
) -> impl IntoElement {
    view()
        .min_h(px(BAR + 36.0))
        .flex_row()
        .items_end()
        .gap_3()
        .px_8()
        .pt_6()
        .pb_4()
        .border_b_1()
        .border_color(move || theme().border)
        .window_drag(true)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_1()
                .child(text(title).title().role(AccessibilityRole::Header))
                .child(text(subtitle).body().muted()),
        )
        .child(view().window_drag(false).child(actions))
}

fn update_row(u: Update) -> impl IntoElement {
    let name = u.skill.clone();
    let n2 = name.clone();
    let busy = computed(move || store::busy(&format!("update:{n2}")));
    view()
        .flex_row()
        .items_center()
        .gap_4()
        .h(px(56.0))
        .px_4()
        .rounded(t::radius_lg)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_0p5()
                .child(text(name.clone()).body().medium())
                .child(text(u.repo.clone()).caption().mono().muted()),
        )
        .child({
            let name = name.clone();
            ui::button(Variant::Ghost, ui::Size::Md, None, "Show skill", move || store::open_skill(&name))
        })
        .child(
            ui::button(
                Variant::Default,
                ui::Size::Md,
                None,
                move || SharedString::from(if busy.get() { "Updating…" } else { "Update" }),
                move || store::update(&name),
            )
            .disabled(move || busy.get()),
        )
}

/// The skills not checked for updates, by why: no source, not a GitHub folder, checks
/// turned off, or the user's own. Each kind names its skills, and offers what fixes it.
fn not_checked() -> impl IntoElement {
    let kinds = computed(move || {
        let Some(s) = store::snapshot() else { return Vec::new() };
        let mut out: Vec<(Unchecked, Vec<String>)> = Vec::new();
        for k in &s.skills {
            if let Some(why) = updates::unchecked(k) {
                match out.iter_mut().find(|(w, _)| *w == why) {
                    Some((_, names)) => names.push(k.name.clone()),
                    None => out.push((why, vec![k.name.clone()])),
                }
            }
        }
        out.sort_by_key(|(why, _)| *why);
        out
    });
    let total = move || kinds.with(|k| k.iter().map(|(_, n)| n.len()).sum::<usize>());
    when(move || total() > 0, move || {
        view()
            .gap_0p5()
            .px_4()
            .pt_6()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .pb_1()
                    .child(text("Not checked").small().semibold().muted().role(AccessibilityRole::Header).flex_1())
                    .child(
                        text(move || {
                            let n = total();
                            SharedString::from(format!("{n} skill{}", if n == 1 { "" } else { "s" }))
                        })
                        .small()
                        .faint(),
                    ),
            )
            .child(dynamic(move || view().children(kinds.get().into_iter().map(unchecked_row)).into_element()))
    })
}

fn unchecked_row((why, names): (Unchecked, Vec<String>)) -> impl IntoElement {
    let (glyph, label) = match why {
        Unchecked::NoSource => (Icon::Unknown, "No source"),
        Unchecked::NotGitHub => (Icon::Alert, "Not from GitHub"),
        Unchecked::Off => (Icon::Pause, "Checks off"),
        Unchecked::Local => (Icon::Laptop, "Local"),
    };
    let count = names.len();
    let first = names.first().cloned().unwrap_or_default();
    let list = names.join(", ");
    let action = match why {
        // Shows the first in the library, where the rest sit in the same group.
        Unchecked::NoSource | Unchecked::NotGitHub => Some(
            ui::button(Variant::Ghost, ui::Size::Sm, None, "Review…", move || {
                store::open_skill(&first);
                store::go(Page::Library);
            })
            .into_element(),
        ),
        Unchecked::Off => {
            let busy_key = format!("checks:{}", names.join(","));
            Some(
                ui::button(
                    Variant::Ghost,
                    ui::Size::Sm,
                    None,
                    if count == 1 { "Turn on" } else { "Turn all on" },
                    move || store::set_skip_checks(names.clone(), false),
                )
                .disabled(move || store::busy(&busy_key))
                .into_element(),
            )
        }
        Unchecked::Local => None,
    };
    view()
        .flex_row()
        .items_center()
        .gap_4()
        .h(px(32.0))
        .child(
            view()
                .w(px(160.0))
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .gap_2()
                .child(icon(glyph, 14.0).text_color(move || {
                    if why == Unchecked::NoSource { t::warning() } else { theme().muted_foreground }
                }))
                .child(text(label).body())
                .child(text(count.to_string()).small().faint().tabular_nums()),
        )
        .child(text(list).small().muted().flex_1().min_w(px(0.0)).number_of_lines(1))
        .child(view().w(px(88.0)).flex_shrink_0().items_end().child(action))
}

fn history_section() -> impl IntoElement {
    let history = computed(store::history);
    when(move || !history.get().is_empty(), move || {
        view()
            .gap_0p5()
            .px_4()
            .pt_6()
            .child(text("Recently updated").small().semibold().muted().role(AccessibilityRole::Header).pb_1())
            .child(dynamic(move || {
                view()
                    .children(history.get().into_iter().map(|h| {
                        let entry = h.clone();
                        let name = h.skill.clone();
                        view()
                            .flex_row()
                            .items_center()
                            .gap_4()
                            .h(px(32.0))
                            .child(text(h.skill.clone()).body().flex_1())
                            .child(text(day(h.at)).small().muted().w(px(80.0)))
                            .child(ui::button(Variant::Ghost, ui::Size::Sm, Some(Icon::Undo), "Undo", move || store::undo(&entry)))
                            .child(ui::button(Variant::Ghost, ui::Size::Sm, None, "Show", move || {
                                store::open_skill(&name);
                                store::go(Page::Library);
                            }))
                    }))
                    .into_element()
            }))
    })
}
