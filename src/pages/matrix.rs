//! The link matrix: every skill against every place. Cells mark changes; Apply makes them.

use std::collections::BTreeMap;

use nsh_base::theme;
use nsh_core::prelude::*;

use super::updates::page_header;
use crate::core::EntryState;
use crate::store;
use crate::ui::{self, Icon, Type, Variant, icon, theme as t};

const CELL: f32 = 76.0;

/// Changes marked and not applied: (skill, target) → link.
type Pending = Signal<BTreeMap<(String, String), bool>>;

pub fn matrix_page() -> impl IntoElement {
    let pending: Pending = signal(BTreeMap::new());
    let count = move || pending.with(BTreeMap::len);
    let columns = computed(move || {
        store::snapshot()
            .map(|s| s.targets.iter().map(|t| (t.id.clone(), t.short_label(), t.is_global())).collect::<Vec<_>>())
            .unwrap_or_default()
    });
    let skills = computed(move || store::snapshot().map(|s| s.skills.iter().map(|k| k.name.clone()).collect::<Vec<_>>()).unwrap_or_default());
    let apply = move || {
        let changes: Vec<(String, String, bool)> = pending.get_untracked().into_iter().map(|((s, t), on)| (s, t, on)).collect();
        pending.set(BTreeMap::new());
        store::apply_links(changes);
    };
    view()
        .flex_1()
        .child(page_header(
            "Link matrix",
            "Every skill against every place. Click cells to mark links to add or remove, then apply them together.",
            view()
                .flex_row()
                .gap_2()
                .child(
                    ui::button(Variant::Default, ui::Size::Md, None, "Discard", move || pending.set(BTreeMap::new()))
                        .disabled(move || count() == 0),
                )
                .child(
                    ui::button(
                        Variant::Primary,
                        ui::Size::Md,
                        None,
                        move || {
                            SharedString::from(match count() {
                                0 => "Apply".to_owned(),
                                1 => "Apply 1 change".to_owned(),
                                n => format!("Apply {n} changes"),
                            })
                        },
                        apply,
                    )
                    .disabled(move || count() == 0 || store::busy("matrix")),
                ),
        ))
        .child(
            scroll().horizontal().flex_1().child(
                view()
                    .flex_1()
                    .px_4()
                    .pt_3()
                    .child(dynamic(move || {
                        let cols = columns.get();
                        untracked(|| head(cols.clone())).into_element()
                    }))
                    .child(
                        scroll().flex_1().child(
                            view()
                                .pb_4()
                                .child(each(
                                    move || skills.get(),
                                    |n: &String| n.clone(),
                                    move |name, _| matrix_row(name.get_untracked(), columns, pending),
                                ))
                                .child(legend()),
                        ),
                    ),
            ),
        )
}

fn head(cols: Vec<(String, String, bool)>) -> impl IntoElement {
    let globals = cols.iter().filter(|c| c.2).count();
    let projects = cols.len() - globals;
    view()
        .child(
            view()
                .flex_row()
                .items_end()
                .h(px(22.0))
                .child(view().w(px(240.0)))
                .child(group_label("Global", globals))
                .child(view().w(px(1.0)))
                .child(group_label("Projects", projects)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .h(px(36.0))
                .border_b_1()
                .border_color(move || theme().border)
                .child(text("Skill").small().medium().muted().w(px(240.0)).pl_4())
                .children(cols.into_iter().enumerate().map(move |(i, (_, label, _))| {
                    view()
                        .flex_row()
                        .child((i == globals).then(|| view().w(px(1.0)).self_stretch().bg(move || theme().border)))
                        .child(text(label).small().medium().w(px(CELL)).text_center().number_of_lines(1))
                })),
        )
}

fn group_label(label: &'static str, n: usize) -> impl IntoElement {
    view()
        .w(px(CELL * n as f32))
        .items_center()
        .child((n > 0).then(|| text(label).caption().semibold().faint()))
}

fn matrix_row(name: String, columns: Memo<Vec<(String, String, bool)>>, pending: Pending) -> impl IntoElement {
    let source = {
        let name = name.clone();
        move || {
            store::snapshot()
                .and_then(|s| s.skill(&name).and_then(|k| k.group().map(|g| g.split('/').next().unwrap_or(g).to_owned())))
                .unwrap_or_else(|| "local".into())
        }
    };
    let selected = {
        let name = name.clone();
        move || store::selected_skill().as_deref() == Some(name.as_str())
    };
    let n2 = name.clone();
    view()
        .flex_row()
        .items_center()
        .h(px(36.0))
        .border_b_1()
        .border_color(move || theme().border)
        .bg(move || if selected() { t::primary_soft() } else { theme().background })
        .child(
            nsh_base::button()
                .on_press(move || store::open_skill(&n2))
                .flex_row()
                .items_baseline()
                .gap_2()
                .w(px(240.0))
                .h_full()
                .pl_4()
                .items_center()
                .hover(|s| s.opacity(0.7))
                .child(text(name.clone()).body().medium().number_of_lines(1).flex_shrink(1.0))
                .child(text(source).caption().mono().faint()),
        )
        .child(dynamic(move || {
            let cols = columns.get();
            let globals = cols.iter().filter(|c| c.2).count();
            let name = name.clone();
            view()
                .flex_row()
                .h_full()
                .children(cols.into_iter().enumerate().map(move |(i, (id, label, _))| {
                    view()
                        .flex_row()
                        .h_full()
                        .child((i == globals).then(|| view().w(px(1.0)).h_full().bg(move || theme().border)))
                        .child(cell(name.clone(), id, label, pending))
                }))
                .into_element()
        }))
}

/// What a cell shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    Off,
    Linked,
    Broken,
    WillLink,
    WillUnlink,
}

fn cell(skill: String, target: String, label: String, pending: Pending) -> impl IntoElement {
    let key = (skill.clone(), target.clone());
    let k2 = key.clone();
    let state = computed(move || {
        let s = store::snapshot();
        let t = s.as_ref().and_then(|s| s.target(&target));
        let linked = t.is_some_and(|t| t.links(&skill));
        let broken = t.is_some_and(|t| {
            t.entries.iter().any(|e| e.name == skill && matches!(e.state, EntryState::Broken { .. }))
        });
        match pending.with(|p| p.get(&k2).copied()) {
            Some(true) => Cell::WillLink,
            Some(false) => Cell::WillUnlink,
            None if linked => Cell::Linked,
            None if broken => Cell::Broken,
            None => Cell::Off,
        }
    });
    let what = move || match state.get() {
        Cell::Off => "not linked",
        Cell::Linked => "linked",
        Cell::Broken => "broken link",
        Cell::WillLink => "will link",
        Cell::WillUnlink => "will unlink",
    };
    let name = format!("{} in {label}", key.0);
    nsh_base::button()
        .on_press(move || {
            let key = key.clone();
            let now = state.get_untracked();
            pending.update(move |p| match now {
                Cell::WillLink | Cell::WillUnlink => {
                    p.remove(&key);
                }
                Cell::Linked => {
                    p.insert(key, false);
                }
                Cell::Off | Cell::Broken => {
                    p.insert(key, true);
                }
            });
        })
        .role(AccessibilityRole::Checkbox)
        .accessibility_label(move || Some(SharedString::from(format!("{name}, {}", what()))))
        .w(px(CELL))
        .h_full()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(move || theme().accent))
        .focus_visible(|s| s.outline(px(2.0)).outline_offset(px(-3.0)).outline_color(move || theme().ring))
        .child(dynamic(move || mark(state.get()).into_element()))
}

fn mark(cell: Cell) -> impl IntoElement {
    let base = view().size(px(18.0)).items_center().justify_center().rounded(t::radius_sm);
    match cell {
        Cell::Off => view().size(px(6.0)).rounded_full().bg(move || theme().border),
        Cell::Linked => base
            .bg(move || theme().primary)
            .child(icon(Icon::Check, 11.0).text_color(move || theme().primary_foreground)),
        Cell::Broken => base
            .bg(t::destructive_soft)
            .border_1()
            .border_color(move || theme().destructive)
            .child(text("!").caption().semibold().text_color(move || theme().destructive)),
        Cell::WillLink => base
            .bg(t::primary_soft)
            .border(px(1.5))
            .border_dashed()
            .border_color(move || theme().primary)
            .child(icon(Icon::Plus, 11.0).text_color(move || theme().primary)),
        Cell::WillUnlink => base
            .bg(t::destructive_soft)
            .border(px(1.5))
            .border_dashed()
            .border_color(move || theme().destructive)
            .child(icon(Icon::Minus, 11.0).text_color(move || theme().destructive)),
    }
}

fn legend() -> impl IntoElement {
    let item = |cell: Cell, label: &'static str| {
        view()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(view().w(px(18.0)).items_center().child(mark(cell)))
            .child(text(label).small().muted())
    };
    view()
        .flex_row()
        .gap_5()
        .px_4()
        .pt_4()
        .child(item(Cell::Linked, "Linked"))
        .child(item(Cell::WillLink, "Will link"))
        .child(item(Cell::WillUnlink, "Will unlink"))
        .child(item(Cell::Broken, "Broken"))
}
