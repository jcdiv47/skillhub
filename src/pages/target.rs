//! A place the hub links into, an agent's global folder or a project: the skills there that the
//! hub doesn't manage (to adopt), broken links (to repair), and the hub's links, by folder.

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::core::{Entry, EntryState, Target};
use crate::store::{self, Page};
use crate::ui::{self, Icon, Tone, Type, Variant, icon, theme as t};

pub fn target_page(id: String) -> View {
    let target = {
        let id = id.clone();
        computed(move || store::snapshot().and_then(|s| s.target(&id).cloned()))
    };
    let title = move || target.get().map(|t| t.label()).unwrap_or_default();
    let subtitle = move || {
        let p = store::places();
        target
            .get()
            .map(|t| {
                let where_ = match t.root() {
                    Some(root) => p.tilde(root),
                    None => p.tilde(&t.link_dir),
                };
                let n = t.linked_count();
                let others = t.entries.iter().filter(|e| matches!(e.state, EntryState::Unmanaged { .. })).count();
                let mut s = format!("{where_} · {n} linked skill{}", if n == 1 { "" } else { "s" });
                if others > 0 {
                    s.push_str(&format!(", {others} the hub doesn't manage"));
                }
                SharedString::from(s)
            })
            .unwrap_or_default()
    };
    let folder = move || target.get_untracked().map(|t| t.root().map(|r| r.to_path_buf()).unwrap_or(t.link_dir.clone()));
    let is_project = move || target.get().is_some_and(|t| !t.is_global());

    view()
        .flex_1()
        .child(
            view()
                .min_h(px(crate::shell::BAR + 36.0))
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
                        .child(text(subtitle).body().muted().number_of_lines(1)),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .window_drag(false)
                        .child(super::detail::open_in_button(folder))
                        .child(ui::icon_button(Icon::Folder, ui::Size::Md, "Show in Finder", move || {
                            if let Some(f) = folder() {
                                store::reveal(&f);
                            }
                        }))
                        .child(ui::button(Variant::Default, ui::Size::Md, Some(Icon::Grid), "Link skills…", || {
                            store::go(Page::Matrix)
                        }))
                        .child(when(is_project, move || {
                            ui::button(Variant::Ghost, ui::Size::Md, None, "Remove from list", move || {
                                if let Some(root) = target.get_untracked().and_then(|t| t.root().map(|r| r.to_path_buf())) {
                                    store::remove_project(&root);
                                }
                            })
                        })),
                ),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .px_8()
                    .py_6()
                    .gap_8()
                    .child(dynamic(move || match target.get() {
                        None => text("This place is gone.").body().muted().into_element(),
                        Some(t) => untracked(|| sections(t)).into_element(),
                    })),
            ),
        )
}

fn sections(t: Target) -> impl IntoElement {
    let unmanaged: Vec<Entry> = t.entries.iter().filter(|e| matches!(e.state, EntryState::Unmanaged { .. })).cloned().collect();
    let broken: Vec<Entry> = t.entries.iter().filter(|e| matches!(e.state, EntryState::Broken { .. })).cloned().collect();
    let linked: Vec<Entry> = t.entries.iter().filter(|e| matches!(e.state, EntryState::Linked { .. })).cloned().collect();
    let empty = unmanaged.is_empty() && broken.is_empty() && linked.is_empty();
    view()
        .gap_8()
        .child((!unmanaged.is_empty()).then(|| unmanaged_section(unmanaged)))
        .child((!broken.is_empty()).then(|| broken_section(broken)))
        .child((!linked.is_empty()).then(|| linked_section(linked)))
        .child(empty.then(|| {
            view()
                .items_center()
                .gap_2()
                .py_8()
                .child(icon(Icon::Link, 24.0).faint())
                .child(text("Nothing linked here yet").large().semibold())
                .child(text("Link skills from a skill's page, or several at once in the link matrix.").body().muted())
                .child(ui::button(Variant::Default, ui::Size::Md, Some(Icon::Grid), "Open the link matrix", || {
                    store::go(Page::Matrix)
                }))
        }))
}

fn section(title: &'static str, note: &'static str, action: Option<AnyElement>) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .pb_2()
        .child(text(title).large().semibold().role(AccessibilityRole::Header))
        .child(text(note).small().muted().flex_1())
        .child(action)
}

fn unmanaged_section(entries: Vec<Entry>) -> impl IntoElement {
    let all = entries.clone();
    let n = entries.len();
    view()
        .child(section(
            "Not in the hub",
            "Adopting moves the folder into the hub and leaves a link in its place",
            Some(
                ui::button(
                    Variant::Primary,
                    ui::Size::Md,
                    None,
                    if n == 1 { "Adopt it".to_owned() } else { format!("Adopt all {n}") },
                    move || store::adopt_all(all.clone()),
                )
                .disabled(move || store::busy("adopt-all"))
                .into_element(),
            ),
        ))
        .child(
            view()
                .rounded(t::radius_lg)
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().popover)
                .children(entries.into_iter().enumerate().map(|(i, e)| unmanaged_row(e, i > 0))),
        )
}

fn unmanaged_row(e: Entry, divider: bool) -> impl IntoElement {
    let EntryState::Unmanaged { real, is_link, source } = e.state.clone() else { unreachable!() };
    let p = store::places();
    let place = if is_link {
        format!("{}/{} → {}", e.folder, e.name, p.tilde(&real))
    } else {
        format!("{}/{}", e.folder, e.name)
    };
    let key = format!("adopt:{}", e.path.display());
    let taken = store::snapshot_now().is_some_and(|s| s.skill(&e.name).is_some());
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .h(px(56.0))
        .pl_4()
        .pr_3()
        .when(divider, |v| v.border_t_1().border_color(move || theme().border))
        .child(icon(Icon::Folder, 16.0).muted())
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_0p5()
                .child(text(e.name.clone()).body().medium())
                .child(text(place).caption().mono().muted().number_of_lines(1)),
        )
        .child(
            view()
                .w(px(220.0))
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(match (&source, taken) {
                    (_, true) => ui::tag(Tone::Warning, "The hub has one by this name").into_element(),
                    (Some(s), _) => view()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(icon(Icon::Branch, 14.0).text_color(move || theme().primary))
                        .child(text(format!("Source: {}", s.package)).small().number_of_lines(1))
                        .into_element(),
                    (None, _) => text("Will be a local skill").small().muted().into_element(),
                }),
        )
        .child({
            let e2 = e.clone();
            let key2 = key.clone();
            ui::button(Variant::Default, ui::Size::Md, None, "Adopt", move || store::adopt(&e2))
                .disabled(move || taken || store::busy(&key2))
        })
}

fn broken_section(entries: Vec<Entry>) -> impl IntoElement {
    view()
        .child(section("Broken links", "They lead nowhere; agents skip them", None))
        .children(entries.into_iter().map(|e| {
            let EntryState::Broken { target } = e.state.clone() else { unreachable!() };
            let has = store::snapshot_now().is_some_and(|s| s.skill(&e.name).is_some());
            let (e1, e2) = (e.clone(), e.clone());
            entry_row(
                e.name.clone(),
                Some(ui::tag(Tone::Danger, "Broken").into_element()),
                format!("→ {}  (missing)", target.display()),
                true,
                view()
                    .flex_row()
                    .gap_1()
                    .child(has.then(|| ui::button(Variant::Default, ui::Size::Md, None, "Repair", move || store::repair(&e1))))
                    .child(ui::button(Variant::Ghost, ui::Size::Md, None, "Remove link", move || store::remove_link(&e2)))
                    .into_element(),
            )
        }))
}

fn linked_section(entries: Vec<Entry>) -> impl IntoElement {
    let mut folders: Vec<String> = entries.iter().map(|e| e.folder.clone()).collect();
    folders.dedup();
    folders.sort();
    folders.dedup();
    view()
        .child(section("Linked", "By folder", None))
        .children(folders.into_iter().map(move |folder| {
            let here: Vec<Entry> = entries.iter().filter(|e| e.folder == folder).cloned().collect();
            view()
                .pb_3()
                .child(
                    view()
                        .flex_row()
                        .items_end()
                        .gap_2()
                        .h(px(28.0))
                        .pb_1p5()
                        .border_b_1()
                        .border_color(move || theme().border)
                        .child(text(folder.clone()).caption().mono().muted())
                        .child(text(here.len().to_string()).caption().faint()),
                )
                .children(here.into_iter().map(|e| {
                    let EntryState::Linked { skill } = e.state.clone() else { unreachable!() };
                    let e2 = e.clone();
                    let s2 = skill.clone();
                    let s3 = skill.clone();
                    entry_row(
                        e.name.clone(),
                        Some(when(move || store::update_for(&s3).is_some(), || ui::tag(Tone::Warning, "Update")).into_element()),
                        format!("→ store/{skill}"),
                        false,
                        view()
                            .flex_row()
                            .gap_1()
                            .child(ui::button(Variant::Ghost, ui::Size::Md, None, "Show", move || store::open_skill(&s2)))
                            .child(ui::button(Variant::Ghost, ui::Size::Md, None, "Unlink", move || store::remove_link(&e2)))
                            .into_element(),
                    )
                }))
        }))
}

fn entry_row(name: String, tag: Option<AnyElement>, detail: String, danger: bool, actions: AnyElement) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .h(px(40.0))
        .border_b_1()
        .border_color(move || theme().border)
        .child(
            view()
                .w(px(220.0))
                .flex_row()
                .items_center()
                .gap_2()
                .child(text(name).body().medium().number_of_lines(1).flex_shrink(1.0))
                .child(tag),
        )
        .child(
            text(detail)
                .caption()
                .mono()
                .flex_1()
                .number_of_lines(1)
                .text_color(move || if danger { theme().destructive } else { theme().muted_foreground }),
        )
        .child(actions)
}
