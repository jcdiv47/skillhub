//! Updates: what changed upstream since each skill was installed, updating it (the same command
//! again, in the hub), and undoing an update.

use std::collections::BTreeSet;

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::core::{short, updates::Update};
use crate::shell::{BAR, ago, day};
use crate::store::{self, Page};
use crate::ui::{self, Icon, Type, Variant, icon, theme as t};

pub fn updates_page() -> impl IntoElement {
    let state = computed(store::updates);
    let open = signal(BTreeSet::<String>::new());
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
                    "Asking GitHub what changed…".to_owned()
                } else if s.found.is_empty() {
                    match store::last_check() {
                        Some(at) => format!("Everything is up to date. Checked {}.", ago(at)),
                        None => "Not checked yet.".to_owned(),
                    }
                } else {
                    format!(
                        "{} skill{} changed upstream. Updating runs its install command again in the hub; links stay.",
                        s.found.len(),
                        if s.found.len() == 1 { "" } else { "s" }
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
                            .children(s.found.into_iter().map(move |u| update_row(u, open)))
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
                    .child(unchecked_note())
                    .child(history_section()),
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

fn update_row(u: Update, open: Signal<BTreeSet<String>>) -> impl IntoElement {
    let name = u.skill.clone();
    let n2 = name.clone();
    let n3 = name.clone();
    let n4 = name.clone();
    let expanded = computed(move || open.with(|o| o.contains(&n2)));
    let busy = computed(move || store::busy(&format!("update:{n3}")));
    let files = u.files.clone();
    view()
        .rounded(t::radius_lg)
        .border_1()
        .border_color(move || if expanded.get() { theme().border } else { theme().background })
        .bg(move || if expanded.get() { theme().popover } else { theme().background })
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_4()
                .h(px(56.0))
                .pl_2()
                .pr_3()
                .child(
                    nsh_base::button()
                        .on_press(move || {
                            let n = n4.clone();
                            open.update(move |o| {
                                if !o.remove(&n) {
                                    o.insert(n);
                                }
                            })
                        })
                        .accessibility_label(move || {
                            Some(SharedString::from(if expanded.get() { "Hide changes" } else { "Show changes" }))
                        })
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .h(px(44.0))
                        .px_2()
                        .rounded(move || theme().radius)
                        .hover(|s| s.bg(move || theme().accent))
                        .focus_visible(|s| s.outline(px(2.0)).outline_color(move || theme().ring))
                        .child(dynamic(move || {
                            icon(if expanded.get() { Icon::ChevronDown } else { Icon::ChevronRight }, 12.0)
                                .muted()
                                .into_element()
                        }))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap_0p5()
                                .child(text(name.clone()).body().medium())
                                .child(text(u.repo.clone()).caption().mono().muted()),
                        )
                        .child(
                            text(format!("{} → {}", short(&u.from), short(&u.to)))
                                .small()
                                .mono()
                                .muted()
                                .w(px(150.0)),
                        )
                        .child(
                            view()
                                .w(px(120.0))
                                .flex_row()
                                .gap_1()
                                .child(text(format!("+{}", u.additions())).small().text_color(move || theme().primary).tabular_nums())
                                .child(text(format!("−{}", u.deletions())).small().text_color(move || theme().destructive).tabular_nums())
                                .child(
                                    text(format!("· {} file{}", u.files.len(), if u.files.len() == 1 { "" } else { "s" }))
                                        .small()
                                        .muted(),
                                ),
                        ),
                )
                .child({
                    let name = name.clone();
                    view()
                        .flex_row()
                        .gap_1()
                        .child(ui::button(Variant::Ghost, ui::Size::Md, None, "Show skill", move || store::open_skill(&name)))
                        .child({
                            let name = u.skill.clone();
                            ui::button(
                                Variant::Default,
                                ui::Size::Md,
                                None,
                                move || SharedString::from(if busy.get() { "Updating…" } else { "Update" }),
                                move || store::update(&name),
                            )
                            .disabled(move || busy.get())
                        })
                }),
        )
        .child(when(move || expanded.get(), move || diff(files.clone())))
}

fn diff(files: Vec<crate::core::updates::FileChange>) -> impl IntoElement {
    view()
        .border_t_1()
        .border_color(move || theme().border)
        .bg(t::code)
        .children(files.into_iter().map(|f| {
            let patch = f.patch.clone().unwrap_or_else(|| "(GitHub sent no diff for this file.)".into());
            view()
                .gap_1()
                .px_4()
                .py_3()
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(text(f.path.clone()).caption().mono().semibold())
                        .child(text(format!("+{} −{}", f.additions, f.deletions)).caption().muted()),
                )
                .child(view().gap(px(0.0)).children(patch.lines().take(80).map(|line| {
                    let color: fn() -> AdaptiveColor = if line.starts_with('+') {
                        || theme().primary
                    } else if line.starts_with('-') {
                        || theme().destructive
                    } else if line.starts_with("@@") {
                        t::faint
                    } else {
                        || theme().muted_foreground
                    };
                    text(line.to_owned()).small().mono().line_height(px(18.0)).text_color(color).selectable(true)
                })))
        }))
}

fn unchecked_note() -> impl IntoElement {
    let n = move || {
        store::snapshot()
            .map(|s| {
                s.skills
                    .iter()
                    .filter(|k| k.source.as_ref().is_none_or(|src| src.github_repo().is_none() || src.commit.is_none()))
                    .count()
            })
            .unwrap_or(0)
    };
    when(move || n() > 0, move || {
        view()
            .flex_row()
            .items_center()
            .gap_2()
            .px_4()
            .pt_4()
            .child(icon(Icon::Alert, 12.0).faint())
            .child(
                text(move || {
                    SharedString::from(format!(
                        "{} skill{} can't be checked: local, adopted without a commit, or not from GitHub.",
                        n(),
                        if n() == 1 { "" } else { "s" }
                    ))
                })
                .small()
                .faint(),
            )
    })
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
                            .child(
                                text(format!(
                                    "{} → {}",
                                    h.from.as_deref().map(short).unwrap_or("?"),
                                    h.to.as_deref().map(short).unwrap_or("?")
                                ))
                                .small()
                                .mono()
                                .muted()
                                .w(px(150.0)),
                            )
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
