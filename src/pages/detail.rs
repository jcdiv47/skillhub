//! A skill of the hub, read as a document: its name and where it came from, an update when
//! one waits, where it is linked, then its files, SKILL.md first.

use std::path::PathBuf;

use nsh_base::{menu, theme};
use nsh_core::prelude::*;

use super::document;
use crate::core::{self, HubSkill, Origin};
use crate::shell::{BAR, day};
use crate::store;
use crate::ui::{self, ChipState, Icon, Type, Variant, icon, theme as t};

/// The skill the detail shows: the selected one, else the first.
pub fn shown_skill() -> Option<HubSkill> {
    let s = store::snapshot()?;
    let chosen = store::selected_skill();
    chosen.as_deref().and_then(|n| s.skill(n)).or_else(|| s.skills.first()).cloned()
}

/// Opens the file the detail shows in the preferred editor (⌘O).
pub fn edit_shown() {
    if let Some(k) = untracked(shown_skill) {
        document::edit(&k.dir, None);
    }
}

/// The selected skill's pane; the first skill when none is selected.
pub fn detail() -> impl IntoElement {
    let shown = computed(move || shown_skill().map(|k| k.name));
    view().flex_1().child(dynamic(move || match shown.get() {
        Some(name) => untracked(|| skill_pane(name.clone())).key(format!("skill-{name}")).into_element(),
        None => untracked(nothing_selected).into_element(),
    }))
}

fn nothing_selected() -> View {
    view()
        .flex_1()
        .child(view().h(px(BAR)).window_drag(true))
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .p_8()
                .child(icon(Icon::Library, 28.0).faint())
                .child(text("No skill selected").large().semibold())
                .child(text("Pick one from the list, or add skills with ⌘N.").body().muted()),
        )
}

fn skill_pane(name: String) -> View {
    let skill = {
        let name = name.clone();
        computed(move || store::snapshot().and_then(|s| s.skill(&name).cloned()))
    };
    // Each skill opens on its SKILL.md.
    document::show("SKILL.md");
    let name: SharedString = name.into();
    view()
        .flex_1()
        .child(toolbar(skill))
        .child(
            scroll().flex_1().child(
                view()
                    .px_8()
                    .pt_1()
                    .pb_8()
                    .gap_5()
                    .child(header(skill))
                    .child(update_notice(name))
                    .child(source_notice(skill))
                    .child(problems(skill))
                    .child(links_row(skill))
                    .child(document::document(skill)),
            ),
        )
}

fn dir_of(skill: Memo<Option<HubSkill>>) -> Option<PathBuf> {
    skill.get_untracked().map(|k| k.dir)
}

fn toolbar(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    view()
        .h(px(BAR))
        .flex_row()
        .items_center()
        .justify_end()
        .gap_1()
        .pl_8()
        .pr_4()
        .window_drag(true)
        .child(ui::icon_button(Icon::Folder, ui::Size::Md, "Show in Finder", move || {
            if let Some(dir) = dir_of(skill) {
                store::reveal(&dir);
            }
        }).window_drag(false))
        .child(view().window_drag(false).child(more_menu(skill)))
}

/// "Open in <editor>" with a menu of the other editors, Terminal and Finder.
pub fn open_in_button(path: impl Fn() -> Option<PathBuf> + Copy + 'static) -> impl IntoElement {
    let label = move || match store::editor() {
        Some(e) => SharedString::from(format!("Open in {}", e.label)),
        None => "Open in editor".into(),
    };
    let open = signal(false);
    view()
        .flex_row()
        .items_stretch()
        .h(px(28.0))
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().popover)
        .shadow_xs()
        .child(
            nsh_base::button()
                .on_press(move || {
                    if let Some(p) = path() {
                        store::open_in(&p, None);
                    }
                })
                .flex_row()
                .items_center()
                .gap_1p5()
                .pl(px(10.0))
                .pr(px(10.0))
                .rounded_l(move || theme().radius)
                .hover(|s| s.bg(move || theme().accent))
                .active(|s| s.bg(t::pressed))
                .focus_visible(|s| s.outline(px(2.0)).outline_offset(px(2.0)).outline_color(move || theme().ring))
                .child(icon(Icon::Code, 14.0))
                .child(text(label).body().medium()),
        )
        .child(view().w(px(1.0)).bg(move || theme().border))
        .child(
            menu()
                .open(move || Some(open.get()))
                .on_open_change(move |e: &nsh_base::MenuEvent| {
                    if let nsh_base::MenuEvent::OpenChange(next, _) = e {
                        open.set(*next);
                    }
                })
                .offset(px(4.0))
                .align(Align::End)
                .popup_style(ui::popup_motion)
                .popup_starting_style(ui::popup_starting)
                .popup_ending_style(ui::popup_ending)
                .trigger(
                    view()
                        .w(px(24.0))
                        .h_full()
                        .items_center()
                        .justify_center()
                        .rounded_r(move || theme().radius)
                        .bg(move || if open.get() { theme().accent } else { theme().popover.opacity(0.0) })
                        .hover(|s| s.bg(move || theme().accent))
                        .role(AccessibilityRole::Button)
                        .label("Choose an editor")
                        .child(icon(Icon::ChevronDown, 12.0).muted()),
                )
                .child(dynamic(move || {
                    let current = store::editor().map(|e| e.app);
                    view()
                        .children(store::editors().into_iter().map(move |e| {
                            ui::menu_item(e.label, (Some(e.app) == current).then_some("mod+o"), Some(e.app) == current, move || {
                                if let Some(p) = path() {
                                    store::open_in(&p, Some(e.app));
                                }
                            })
                        }))
                        .into_element()
                }))
                .child(ui::separator())
                .child(ui::menu_item("Terminal", None, false, move || {
                    if let Some(p) = path() {
                        store::open_terminal(&p);
                    }
                }))
                .child(ui::menu_item("Finder", None, false, move || {
                    if let Some(p) = path() {
                        store::reveal(&p);
                    }
                })),
        )
}

fn more_menu(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let name = move || skill.get_untracked().map(|k| k.name).unwrap_or_default();
    menu()
        .offset(px(4.0))
        .align(Align::End)
        .popup_style(ui::popup_motion)
        .popup_starting_style(ui::popup_starting)
        .popup_ending_style(ui::popup_ending)
        .trigger(
            view()
                .size(px(28.0))
                .items_center()
                .justify_center()
                .rounded(move || theme().radius)
                .text_color(move || theme().muted_foreground)
                .hover(|s| s.bg(move || theme().accent).text_color(move || theme().foreground))
                .role(AccessibilityRole::Button)
                .label("More")
                .child(icon(Icon::More, 16.0)),
        )
        .child(ui::menu_item("Copy path", None, false, move || {
            if let Some(dir) = dir_of(skill) {
                store::copy(dir.display().to_string(), "the path");
            }
        }))
        .child(
            ui::menu_item("Copy install command", None, false, move || {
                if let Some(k) = skill.get_untracked()
                    && let Some(s) = k.repo_source()
                {
                    store::copy(s.command(&k.name), "the command");
                }
            })
            .disabled(move || !has_source(skill)),
        )
        .child(
            ui::menu_item("Reinstall", None, false, move || store::update(&name()))
                .disabled(move || !has_source(skill) || store::busy(&format!("update:{}", name()))),
        )
        .child(ui::separator())
        .child(ui::menu_item("Set source…", None, false, move || super::source::open_source(&name())))
        // What it offers depends on where the skill came from, so it follows the skill.
        .child(dynamic(move || {
            let Some(k) = skill.get() else { return view().into_element() };
            match k.origin() {
                // Only a GitHub folder is checked, so only it has checks to turn off.
                Origin::Repo(_) if core::updates::can_check(&k) => {
                    let skip = k.skip_checks;
                    ui::menu_item("Skip update checks", None, skip, move || {
                        store::set_skip_checks(vec![name()], !skip)
                    })
                    .into_element()
                }
                // Marked by the user, so the user can take it back; a skill installed from a
                // folder is local by its source.
                Origin::Local if k.local => {
                    ui::menu_item("Local skill", None, true, move || store::set_local(&name(), false)).into_element()
                }
                Origin::Repo(_) | Origin::Local => view().into_element(),
                Origin::Unknown => {
                    ui::menu_item("Mark as local", None, false, move || store::set_local(&name(), true)).into_element()
                }
            }
        }))
        .child(ui::separator())
        .child(ui::danger_menu_item("Move to Trash…", move || store::remove_skill(&name())))
}

/// Whether the skill came from a repository it can be installed from again.
fn has_source(skill: Memo<Option<HubSkill>>) -> bool {
    skill.get().is_some_and(|k| k.repo_source().is_some())
}

fn header(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let k = move || skill.get();
    view()
        .gap_2()
        .child(
            text(move || k().map(|k| k.name).unwrap_or_default())
                .title()
                .role(AccessibilityRole::Header)
                .selectable(true),
        )
        .child(
            text(move || {
                k().map(|k| if k.description.is_empty() { "No description.".into() } else { k.description })
                    .unwrap_or_default()
            })
            .large()
            .line_height(px(22.0))
            .muted()
            .max_w(px(620.0))
            .selectable(true),
        )
        .child(provenance(skill))
}

fn provenance(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let k = move || skill.get();
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .pt_1()
        .child(dynamic(move || {
            let Some(k) = k() else { return view().into_element() };
            match k.origin() {
                Origin::Repo(package) => view()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(icon(Icon::Branch, 14.0).muted())
                    .child(text(package.to_owned()).small().mono())
                    .child(k.source.as_ref().and_then(|s| s.short_commit()).map(|c| text(c.to_owned()).small().mono().muted()))
                    .child(k.skip_checks.then(|| {
                        view().pl_1p5().child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .h(px(20.0))
                                .px(px(7.0))
                                .rounded_full()
                                .bg(move || theme().muted)
                                .child(icon(Icon::Pause, 11.0).muted())
                                .child(text("Update checks off").small().medium().muted()),
                        )
                    }))
                    .into_element(),
                Origin::Local => view()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(icon(Icon::Laptop, 14.0).muted())
                    .child(text("Local").small())
                    .into_element(),
                Origin::Unknown => view()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(icon(Icon::Unknown, 14.0).faint())
                    .child(text("No source").small().muted())
                    .into_element(),
            }
        }))
        .child(text("·").small().faint())
        .child(
            text(move || match k().and_then(|k| k.installed_at) {
                Some(ms) => format!("Installed {}", day(ms)).into(),
                None => SharedString::default(),
            })
            .small()
            .muted(),
        )
}

fn update_notice(name: SharedString) -> impl IntoElement {
    let n2 = name.clone();
    let up = computed(move || store::update_for(&n2));
    let n3 = name.clone();
    let busy = computed(move || store::busy(&format!("update:{n3}")));
    when(move || up.get().is_some(), move || {
        let name = name.clone();
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .py(px(6.0))
            .pl(px(14.0))
            .pr(px(6.0))
            .rounded(move || theme().radius)
            .bg(t::warning_soft)
            .role(AccessibilityRole::Alert)
            .child(icon(Icon::Updates, 16.0).text_color(t::warning))
            .child(text("Update available").body().medium().flex_shrink_0())
            .child(
                text("A newer version is on GitHub. Links stay as they are.")
                    .small()
                    .muted()
                    .flex_1()
                    .min_w(px(0.0))
                    .number_of_lines(1),
            )
            .child(
                ui::button(
                    Variant::Primary,
                    ui::Size::Md,
                    None,
                    move || SharedString::from(if busy.get() { "Updating…" } else { "Update" }),
                    move || store::update(&name),
                )
                .disabled(busy),
            )
    })
}

/// For a skill nothing records the source of: where is it from? Its own, or a GitHub folder.
fn source_notice(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let unknown = computed(move || skill.get().is_some_and(|k| k.origin() == Origin::Unknown));
    let name = move || skill.get_untracked().map(|k| k.name).unwrap_or_default();
    when(move || unknown.get(), move || {
        let busy = move || store::busy(&format!("local:{}", name()));
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .py(px(10.0))
            .pl(px(14.0))
            .pr(px(10.0))
            .rounded(move || theme().radius)
            .border_1()
            .border_color(move || theme().border)
            .bg(t::code)
            .child(icon(Icon::Question, 16.0).muted())
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap_0p5()
                    .child(text("Where is this skill from?").body().medium())
                    .child(
                        text("SkillHub can't check it for updates. Wrote it yourself? Mark it local.")
                            .small()
                            .muted(),
                    ),
            )
            .child(
                ui::button(Variant::Default, ui::Size::Md, None, "Mark as local", move || store::set_local(&name(), true))
                    .disabled(busy),
            )
            .child(ui::button(Variant::Default, ui::Size::Md, None, "Set source…", move || {
                super::source::open_source(&name())
            }))
    })
}

/// Where the skill is linked, on one line: a chip for each place it is linked (or broken in),
/// and "Link…" with the other places.
fn links_row(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let name = move || skill.get().map(|k| k.name).unwrap_or_default();
    // A place shows as a chip while the skill is linked there or its link there is broken.
    let present = move |t: &core::Target, n: &str| {
        t.links(n) || t.entries.iter().any(|e| e.name == n && matches!(e.state, core::EntryState::Broken { .. }))
    };
    let linked = computed(move || {
        let n = name();
        store::snapshot()
            .map(|s| s.targets.iter().filter(|t| present(t, &n)).map(|t| t.id.clone()).collect::<Vec<_>>())
            .unwrap_or_default()
    });
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(text("Linked in").small().muted().w(px(64.0)).flex_shrink_0())
        .child(each(move || linked.get(), |id: &String| id.clone(), move |id, _| target_chip(id.get_untracked(), name)))
        .child(when(move || linked.with(Vec::is_empty), || text("Nowhere yet").body().faint()))
        .child(link_menu(name, present))
}

/// "Link…": the places the skill isn't linked in, a press links it there; and "Add project…".
fn link_menu(
    name: impl Fn() -> String + Copy + 'static,
    present: impl Fn(&core::Target, &str) -> bool + Copy + 'static,
) -> impl IntoElement {
    let open = signal(false);
    ui::dropdown(open, None, ui::menu_trigger(Some(Icon::Plus), "Link…", open)).child(dynamic(move || {
        let n = name();
        let targets = store::snapshot().map(|s| s.targets.clone()).unwrap_or_default();
        let off = |global: bool| -> Vec<core::Target> {
            targets.iter().filter(|t| t.is_global() == global && !present(t, &n)).cloned().collect()
        };
        let item = move |t: core::Target| {
            let id = t.id.clone();
            ui::menu_item(t.label(), None, false, move || store::toggle_link(&name(), &id))
        };
        let (globals, projects) = (off(true), off(false));
        view()
            .child((!globals.is_empty()).then(|| ui::menu_header("Agents")))
            .children(globals.into_iter().map(item))
            .child((!projects.is_empty()).then(|| ui::menu_header("Projects")))
            .children(projects.into_iter().map(item))
            .child(ui::separator())
            .child(ui::menu_item("Add project…", None, false, store::add_project))
            .into_element()
    }))
}

fn target_chip(id: String, name: impl Fn() -> String + Copy + 'static) -> impl IntoElement {
    let id2 = id.clone();
    let target = computed(move || store::snapshot().and_then(|s| s.target(&id2).cloned()));
    let busy = {
        let id = id.clone();
        move || store::busy(&format!("link:{}:{id}", name()))
    };
    let state = move || {
        let n = name();
        match target.get() {
            Some(t) if t.links(&n) => ChipState::Linked,
            Some(t) if t.entries.iter().any(|e| e.name == n && matches!(e.state, core::EntryState::Broken { .. })) => {
                ChipState::Broken
            }
            _ => ChipState::Off,
        }
    };
    let t0 = target.get_untracked();
    let label = t0.as_ref().map(|t| t.label()).unwrap_or_default();
    let note = t0.as_ref().and_then(|t| {
        t.root().and_then(|root| {
            t.link_dir
                .strip_prefix(root)
                .ok()
                .and_then(|rel| rel.components().next())
                .map(|c| SharedString::from(c.as_os_str().to_string_lossy().into_owned()))
        })
    });
    let id3 = id.clone();
    ui::link_chip(state, label, note, move || {
        let n = name();
        match state() {
            ChipState::Broken => {
                if let Some(e) = target.get_untracked().and_then(|t| t.entries.iter().find(|e| e.name == n).cloned()) {
                    store::repair(&e);
                }
            }
            _ => store::toggle_link(&n, &id3),
        }
    })
    .disabled(busy)
    .key(id)
}

/// What is wrong with the skill's SKILL.md, when something is: agents may skip it.
fn problems(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let problems = computed(move || skill.get().map(|k| k.problems).unwrap_or_default());
    when(move || !problems.get().is_empty(), move || {
        view()
            .gap_2()
            .child(dynamic(move || {
                view()
                    .gap_2()
                    .children(problems.get().into_iter().map(|p| {
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(icon(Icon::Alert, 14.0).text_color(move || {
                                if p.severity == core::Severity::Error { theme().destructive } else { t::warning() }
                            }))
                            .child(text(p.message).body())
                    }))
                    .into_element()
            }))
    })
}
