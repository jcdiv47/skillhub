//! A skill of the hub: where it is linked, where it came from, what it says, and its files.

use std::path::PathBuf;

use nsh_base::{menu, text_view, theme};
use nsh_core::prelude::*;

use super::files;
use crate::core::{self, HubSkill, files as core_files, frontmatter};
use crate::shell::{BAR, day};
use crate::store;
use crate::ui::{self, ChipState, Icon, Tone, Type, Variant, icon, theme as t};

/// The detail's sections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    Files,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TabState(Tab);

pub fn tab() -> Tab {
    global::<TabState>().get().0
}

pub fn set_tab(t: Tab) {
    global::<TabState>().set(TabState(t));
}

/// The selected skill's pane; the first skill when none is selected.
pub fn detail() -> impl IntoElement {
    let shown = computed(move || {
        let s = store::snapshot()?;
        let chosen = store::selected_skill();
        chosen
            .as_deref()
            .and_then(|n| s.skill(n))
            .or_else(|| s.skills.first())
            .map(|k| k.name.clone())
    });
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
                    .gap_6()
                    .child(header(skill))
                    .child(update_notice(name.clone()))
                    .child(ui::segmented(
                        tab,
                        vec![
                            (Tab::Overview, "Overview".into(), None),
                            (Tab::Files, "Files".into(), None),
                        ],
                        set_tab,
                        "Sections",
                    ))
                    .child(dynamic(move || match tab() {
                        Tab::Overview => untracked(|| overview(skill)).into_element(),
                        Tab::Files => untracked(|| files::files(skill)).into_element(),
                    })),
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
        .child(view().window_drag(false).child(open_in_button(move || dir_of(skill))))
        .child(view().w(px(4.0)))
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
        .child(ui::menu_item("Copy install command", None, false, move || {
            if let Some(k) = skill.get_untracked()
                && let Some(s) = &k.source
            {
                store::copy(s.command(&k.name), "the command");
            }
        }))
        .child(ui::menu_item("Open in Terminal", None, false, move || {
            if let Some(dir) = dir_of(skill) {
                store::open_terminal(&dir);
            }
        }))
        .child(ui::menu_item("Set source…", None, false, move || super::source::open_source(&name())))
        .child(ui::separator())
        .child(ui::menu_item("Move to Trash…", None, false, move || store::remove_skill(&name())))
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
    let sep = || text("·").small().faint();
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .pt_1()
        .child(dynamic(move || match k().and_then(|k| k.source) {
            Some(src) if src.kind != "local" => view()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(icon(Icon::Branch, 14.0).muted())
                .child(text(src.package.clone()).small().mono())
                .child(src.short_commit().map(|c| text(c.to_owned()).small().mono().muted()))
                .into_element(),
            _ => ui::tag(Tone::Neutral, "Local").into_element(),
        }))
        .child(sep())
        .child(
            text(move || match k().and_then(|k| k.installed_at) {
                Some(ms) => format!("Installed {}", day(ms)).into(),
                None => SharedString::default(),
            })
            .small()
            .muted(),
        )
        .child(sep())
        .child(
            text(move || match k() {
                Some(k) => format!(
                    "{} file{}, {}",
                    k.files,
                    if k.files == 1 { "" } else { "s" },
                    core_files::human_size(k.bytes)
                )
                .into(),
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
            .py(px(10.0))
            .pl(px(14.0))
            .pr(px(10.0))
            .rounded(t::radius_lg)
            .bg(t::warning_soft)
            .role(AccessibilityRole::Alert)
            .child(icon(Icon::Updates, 16.0).text_color(t::warning))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap_0p5()
                    .child(text("Update available").body().medium())
                    .child(text("A newer version is on GitHub. Links stay as they are.").small().muted()),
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

fn overview(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    view()
        .gap_6()
        .child(links_section(skill))
        .child(source_section(skill))
        .child(problems_section(skill))
        .child(readme_section(skill))
}

fn section_title(title: &'static str, note: impl IntoReactive<SharedString>) -> impl IntoElement {
    view()
        .flex_row()
        .items_baseline()
        .gap_2()
        .child(text(title).large().semibold().role(AccessibilityRole::Header))
        .child(text(note).small().muted().flex_1())
}

fn links_section(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let name = move || skill.get().map(|k| k.name).unwrap_or_default();
    let summary = move || {
        let n = name();
        store::snapshot()
            .map(|s| {
                let linked = s.links_of(&n);
                format!("{linked} of {} places · click to link or unlink", s.targets.len())
            })
            .unwrap_or_default()
    };
    view()
        .gap_3()
        .child(section_title("Linked in", summary))
        .child(chip_row("Global", true, name))
        .child(chip_row("Projects", false, name))
}

fn chip_row(label: &'static str, global: bool, name: impl Fn() -> String + Copy + 'static) -> impl IntoElement {
    let ids = move || {
        store::snapshot()
            .map(|s| {
                s.targets
                    .iter()
                    .filter(|t| t.is_global() == global)
                    .map(|t| t.id.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    view()
        .flex_row()
        .items_start()
        .gap_2()
        .child(text(label).small().muted().w(px(64.0)).flex_shrink_0().pt(px(6.0)))
        .child(
            view()
                .flex_1()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(each(ids, |id: &String| id.clone(), move |id, _| target_chip(id.get_untracked(), name)))
                .child((!global).then(|| {
                    ui::button(Variant::Ghost, ui::Size::Md, Some(Icon::Plus), "Add project…", store::add_project)
                })),
        )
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

fn source_section(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    dynamic(move || {
        let Some(k) = skill.get() else { return view().into_element() };
        match &k.source {
            Some(src) if src.kind != "local" => {
                let command = src.command(&k.name);
                let copy_text = command.clone();
                let name = k.name.clone();
                let key = format!("update:{name}");
                let busy = computed(move || store::busy(&key));
                view()
                    .gap_2()
                    .child(section_title("Source", "Updating runs this again in the hub"))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .h(px(36.0))
                            .pl_3()
                            .pr(px(6.0))
                            .rounded(move || theme().radius)
                            .bg(t::code)
                            .border_1()
                            .border_color(move || theme().border)
                            .child(text("$").small().mono().faint())
                            .child(text(command).small().mono().flex_1().number_of_lines(1).selectable(true))
                            .child(ui::icon_button(Icon::Copy, ui::Size::Sm, "Copy command", move || {
                                store::copy(copy_text.clone(), "the command")
                            }))
                            .child(
                                ui::button(
                                    Variant::Ghost,
                                    ui::Size::Sm,
                                    None,
                                    move || SharedString::from(if busy.get() { "Reinstalling…" } else { "Reinstall" }),
                                    move || store::update(&name),
                                )
                                .disabled(busy),
                            ),
                    )
                    .into_element()
            }
            _ => {
                let name = k.name.clone();
                view()
                    .gap_2()
                    .child(section_title("Source", "None recorded"))
                    .child(
                        text("SkillHub can't check this skill for updates. If it's in a GitHub repository, set its source; otherwise edit its files in your editor.")
                            .body()
                            .muted(),
                    )
                    .child(
                        view().flex_row().child(ui::button(Variant::Default, ui::Size::Md, None, "Set source…", move || {
                            super::source::open_source(&name)
                        })),
                    )
                    .into_element()
            }
        }
    })
}

fn problems_section(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let problems = computed(move || skill.get().map(|k| k.problems).unwrap_or_default());
    when(move || !problems.get().is_empty(), move || {
        view()
            .gap_2()
            .child(section_title("Problems", "Agents may skip this skill"))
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

fn readme_section(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let path = move || skill.get().map(|k| k.dir.join("SKILL.md"));
    let body = resource(path, |path, _| async move {
        blocking(move || std::fs::read_to_string(&path).map(|doc| frontmatter::parse_frontmatter(&doc).body))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    });
    view()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(section_title("SKILL.md", "Instructions the agent reads"))
                .child(ui::button(Variant::Ghost, ui::Size::Sm, None, "All files", || set_tab(Tab::Files))),
        )
        .child(
            text_view()
                .markdown(move || body.get().map(|b| SharedString::from(b.trim().to_owned())))
                .selectable(true)
                .gap_3()
                .max_w(px(680.0))
                .text_size(px(t::size::BODY))
                .line_height(px(20.0))
                .text_color(move || theme().foreground),
        )
}
