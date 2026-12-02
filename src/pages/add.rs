//! Adding skills: paste what `npx skills add` takes, pick the skills the package offers, pick
//! where to link them.

use std::collections::BTreeSet;

use nsh_base::{checkbox, theme};
use nsh_core::prelude::*;

use crate::core::install::{self, Listed};
use crate::store;
use crate::ui::{self, ChipState, Icon, Type, Variant, icon, theme as t};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct AddOpen(bool);

/// Opens the add dialog.
pub fn open_add() {
    global::<AddOpen>().set(AddOpen(true));
}

fn close() {
    global::<AddOpen>().set(AddOpen(false));
}

pub fn add_dialog() -> impl IntoElement {
    ui::modal(move || global::<AddOpen>().get().0, "Add skills", 560.0, close, add_content)
}

fn add_content() -> impl IntoElement {
    let source = signal(String::new());
    // The package being listed, set when the user asks to look.
    let looked = signal(None::<install::Request>);
    let error = signal(None::<String>);
    let listed = resource(
        move || looked.get().map(|r| r.package),
        |package, _| store::list_package(package),
    );
    let chosen = signal(BTreeSet::<String>::new());
    let installed = move || store::snapshot().map(|s| s.skills.iter().map(|k| k.name.clone()).collect::<BTreeSet<_>>()).unwrap_or_default();
    // A new list chooses what the command named, else every skill not installed yet.
    effect(move || {
        let Some(list) = listed.get() else { return };
        let named = untracked(move || looked.get().map(|r| r.skills).unwrap_or_default());
        let have = untracked(installed);
        let pick: BTreeSet<String> = list
            .iter()
            .filter(|l| if named.is_empty() { !have.contains(&l.name) } else { named.contains(&l.name) })
            .map(|l| l.name.clone())
            .collect();
        chosen.set(pick);
    });
    let defaults = untracked(store::config).default_targets;
    let targets = signal(if defaults.is_empty() {
        ["global:claude", "global:agents"].map(String::from).into_iter().collect::<BTreeSet<_>>()
    } else {
        defaults.into_iter().collect()
    });

    let look = move || match install::parse(&source.get_untracked()) {
        Ok(request) => {
            error.set(None);
            looked.set(Some(request));
        }
        Err(e) => error.set(Some(e)),
    };
    let busy = move || store::busy("install");
    let submit = move || {
        let Some(request) = looked.get_untracked() else {
            look();
            return;
        };
        let skills: Vec<String> = chosen.get_untracked().into_iter().collect();
        if skills.is_empty() {
            return;
        }
        store::install(request, skills, targets.get_untracked().into_iter().collect(), close);
    };
    let field_ref = element_ref();

    view()
        .child(
            view()
                .gap_1()
                .p_5()
                .pb_4()
                .child(text("Add skills").large().semibold().role(AccessibilityRole::Header))
                .child(
                    text("Paste an install command, a GitHub repo or a folder. The hub keeps one copy and links it where you choose.")
                        .small()
                        .muted(),
                ),
        )
        .child(
            view()
                .gap_1p5()
                .px_5()
                .pb_4()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            ui::field(source, "npx skills add owner/repo")
                                .element_ref(&field_ref)
                                .auto_focus(true)
                                .label("Source")
                                .on_submit(move |_: &str| look())
                                .flex_1()
                                .h(px(36.0))
                                .mono()
                                .small(),
                        )

                )
                .child(dynamic(move || {
                    if let Some(e) = error.get() {
                        return text(e).caption().text_color(move || theme().destructive).into_element();
                    }
                    text("Also takes owner/repo, a GitHub URL or a folder. Return finds the skills it offers.")
                        .caption()
                        .muted()
                        .into_element()
                })),
        )
        .child(dynamic(move || {
            if looked.get().is_none() {
                return view().into_element();
            }
            if listed.loading() && listed.get().is_none() {
                return status_line("Looking for skills… (the first run downloads the skills CLI)").into_element();
            }
            if let Some(e) = listed.error() {
                return status_line(&e).text_color(move || theme().destructive).into_element();
            }
            let list = listed.get().unwrap_or_default();
            untracked(|| picker(list, chosen, installed).into_element())
        }))
        .child(when(move || listed.get().is_some(), move || targets_section(targets)))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .py_3()
                .pl_5()
                .pr_4()
                .border_t_1()
                .border_color(move || theme().border)
                .bg(t::code)
                .child(
                    text({
                        let p = store::places();
                        format!("→ {}", p.tilde(&p.store()))
                    })
                    .caption()
                    .mono()
                    .muted()
                    .flex_1()
                    .number_of_lines(1),
                )
                .child(ui::button(Variant::Default, ui::Size::Md, None, "Cancel", close))
                .child(
                    ui::button(
                        Variant::Primary,
                        ui::Size::Md,
                        None,
                        move || {
                            let n = chosen.with(BTreeSet::len);
                            SharedString::from(if busy() {
                                "Adding…".to_owned()
                            } else if listed.get().is_none() {
                                "Find skills".to_owned()
                            } else {
                                format!("Add {n} skill{}", if n == 1 { "" } else { "s" })
                            })
                        },
                        submit,
                    )
                    .disabled(move || busy() || (listed.get().is_some() && chosen.with(BTreeSet::is_empty))),
                ),
        )
}

fn status_line(message: &str) -> View {
    view()
        .px_5()
        .py_4()
        .border_t_1()
        .border_color(move || theme().border)
        .child(text(message.to_owned()).body().muted())
}

fn picker(list: Vec<Listed>, chosen: Signal<BTreeSet<String>>, installed: impl Fn() -> BTreeSet<String> + Copy + 'static) -> impl IntoElement {
    let names: Vec<String> = list.iter().map(|l| l.name.clone()).collect();
    let open_names: Vec<String> = names.iter().filter(|n| !untracked(installed).contains(*n)).cloned().collect();
    let total = list.len();
    let all = open_names.clone();
    view()
        .border_t_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .h(px(36.0))
                .px_5()
                .bg(t::code)
                .border_b_1()
                .border_color(move || theme().border)
                .child(
                    checkbox()
                        .checked(move || chosen.with(|c| !c.is_empty() && c.len() >= all.len()))
                        .indeterminate({
                            let all = open_names.clone();
                            move || chosen.with(|c| !c.is_empty() && c.len() < all.len())
                        })
                        .on_change({
                            let all = open_names.clone();
                            move |on: &bool| chosen.set(if *on { all.iter().cloned().collect() } else { BTreeSet::new() })
                        })
                        .accessibility_label("Choose all")
                        .flex_row()
                        .items_center()
                        .gap_2p5()
                        .indicator_style(|s| {
                            s.size(px(16.0))
                                .items_center()
                                .justify_center()
                                .rounded(t::radius_sm)
                                .border(px(1.5))
                                .border_color(move || theme().border)
                                .bg(move || theme().popover)
                                .checked(|s| s.bg(move || theme().primary).border_color(move || theme().primary))
                                .indeterminate(|s| s.bg(move || theme().primary).border_color(move || theme().primary))
                        })
                        .indicator(view().w(px(8.0)).h(px(2.0)).rounded_full().bg(move || theme().primary_foreground))
                        .child(
                            text(move || SharedString::from(format!("{} of {total} chosen", chosen.with(BTreeSet::len))))
                                .small()
                                .medium(),
                        ),
                ),
        )
        .child(
            scroll().max_h(px(264.0)).child(
                view().py_1().children(list.into_iter().map(move |l| {
                    let name = l.name.clone();
                    let n2 = name.clone();
                    let have = untracked(installed).contains(&name);
                    let detail = if have { "Already in the hub. Update it from Updates.".to_owned() } else { l.description.clone() };
                    view().px_5().py(px(7.0)).child(ui::checkbox(
                        move || chosen.with(|c| c.contains(&n2)),
                        have,
                        move |on| {
                            let name = name.clone();
                            chosen.update(move |c| {
                                if on {
                                    c.insert(name);
                                } else {
                                    c.remove(&name);
                                }
                            })
                        },
                        l.name.clone(),
                        detail,
                    ))
                })),
            ),
        )
}

fn targets_section(targets: Signal<BTreeSet<String>>) -> impl IntoElement {
    let ids = move || store::snapshot().map(|s| s.targets.iter().map(|t| (t.id.clone(), t.label())).collect::<Vec<_>>()).unwrap_or_default();
    view()
        .gap_2()
        .px_5()
        .py_4()
        .border_t_1()
        .border_color(move || theme().border)
        .child(text("Link into").small().medium())
        .child(
            view().flex_row().flex_wrap().gap_1p5().child(dynamic(move || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_1p5()
                    .children(ids().into_iter().map(move |(id, label)| {
                        let i2 = id.clone();
                        let i3 = id.clone();
                        ui::link_chip(
                            move || if targets.with(|t| t.contains(&i2)) { ChipState::Linked } else { ChipState::Off },
                            label,
                            None,
                            move || {
                                let id = i3.clone();
                                targets.update(move |t| {
                                    if !t.remove(&id) {
                                        t.insert(id);
                                    }
                                })
                            },
                        )
                    }))
                    .into_element()
            })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(icon(Icon::Link, 12.0).faint())
                .child(text("Starts from your last choice. Links can change any time.").caption().faint()),
        )
}
