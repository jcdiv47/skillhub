//! The library: the hub's skills grouped by where they came from, and the selected one beside
//! them.

use std::collections::BTreeSet;

use nsh_base::theme;
use nsh_core::{element::Position, prelude::*};

use super::{add, detail};
use crate::core::Origin;
use crate::shell::BAR;
use crate::store;
use crate::ui::{self, Icon, Tone, Type, Variant, icon, theme as t};

/// A row of the list: a group's header, or a skill.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    Header {
        key: String,
        label: SharedString,
        mono: bool,
        count: usize,
        collapsed: bool,
        updates: bool,
    },
    Skill {
        name: SharedString,
        description: SharedString,
        links: usize,
        update: bool,
        problem: bool,
        /// Its update checks are off.
        paused: bool,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Row::Header { key, .. } => format!("g:{key}"),
            Row::Skill { name, .. } => format!("s:{name}"),
        }
    }
}

/// The groups the user folded.
#[derive(Clone, Debug, Default, PartialEq)]
struct Collapsed(BTreeSet<String>);

/// The library's filter text, kept while the user visits other pages.
#[derive(Clone, Debug, Default, PartialEq)]
struct Filter(String);

pub fn library() -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .child(list_pane())
        .child(view().flex_1().min_w(px(0.0)).child(detail::detail()))
}

fn list_pane() -> impl IntoElement {
    let query = signal(global::<Filter>().get_untracked().0);
    effect(move || {
        let q = query.get();
        global::<Filter>().set(Filter(q));
    });
    let search = element_ref();
    on_key("mod+f", move |_| search.focus());

    let rows = computed(move || {
        let Some(s) = store::snapshot() else { return Vec::new() };
        let collapsed = global::<Collapsed>().get();
        let updates = store::updates();
        let q = query.get().trim().to_lowercase();
        let matches = |k: &crate::core::HubSkill| {
            q.is_empty()
                || k.name.to_lowercase().contains(&q)
                || k.description.to_lowercase().contains(&q)
                || k.group().is_some_and(|g| g.to_lowercase().contains(&q))
        };
        let mut out = Vec::new();
        let mut i = 0;
        while i < s.skills.len() {
            let origin = s.skills[i].origin();
            let members: Vec<&crate::core::HubSkill> =
                s.skills[i..].iter().take_while(|k| k.origin() == origin).collect();
            i += members.len();
            let shown: Vec<&&crate::core::HubSkill> = members.iter().filter(|k| matches(k)).collect();
            if shown.is_empty() {
                continue;
            }
            let (key, label) = match origin {
                Origin::Repo(package) => (package.to_owned(), package.to_owned()),
                Origin::Local => ("local".to_owned(), "Local".to_owned()),
                Origin::Unknown => ("unknown".to_owned(), "No source".to_owned()),
            };
            let folded = collapsed.0.contains(&key) && q.is_empty();
            out.push(Row::Header {
                label: label.into(),
                mono: matches!(origin, Origin::Repo(_)),
                count: shown.len(),
                collapsed: folded,
                updates: shown.iter().any(|k| updates.found.iter().any(|u| u.skill == k.name)),
                key,
            });
            if folded {
                continue;
            }
            for k in shown {
                out.push(Row::Skill {
                    name: k.name.clone().into(),
                    description: k.description.clone().into(),
                    links: s.links_of(&k.name),
                    update: updates.found.iter().any(|u| u.skill == k.name),
                    problem: !k.problems.is_empty(),
                    paused: k.skip_checks && k.group().is_some(),
                });
            }
        }
        out
    });

    view()
        .w(px(304.0))
        .flex_shrink_0()
        .border_r_1()
        .border_color(move || theme().border)
        .child(
            view()
                .h(px(BAR))
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .window_drag(true)
                .child(ui::search_field(query, "Filter skills", search).window_drag(false))
                .child(
                    view()
                        .window_drag(false)
                        .child(ui::button(Variant::Default, ui::Size::Md, Some(Icon::Plus), "Add", add::open_add)),
                ),
        )
        .child(
            view().flex_1().child(
                virtual_list(move || rows.with(Vec::len), move |at| list_row(rows, at))
                    .keys(move || rows.with(|r| r.iter().map(Row::key).collect::<Vec<_>>()))
                    .estimated_item_size(px(48.0))
                    .content_padding_x(px(8.0))
                    .empty(empty_list(query))
                    .flex_1(),
            ),
        )
}

fn empty_list(query: Signal<String>) -> impl IntoElement {
    view()
        .p_6()
        .gap_3()
        .items_center()
        .child(dynamic(move || {
            let loaded = store::snapshot().is_some();
            let q = query.get();
            if !loaded {
                text("Reading the hub…").body().muted().into_element()
            } else if !q.is_empty() {
                text(format!("No skill matches \u{201c}{q}\u{201d}."))
                    .body()
                    .muted()
                    .text_center()
                    .into_element()
            } else {
                view()
                    .gap_3()
                    .items_center()
                    .child(text("The hub is empty").large().semibold())
                    .child(
                        text("Add skills with an npx skills command, or adopt the ones already in your agents' folders.")
                            .body()
                            .muted()
                            .text_center(),
                    )
                    .child(ui::button(Variant::Primary, ui::Size::Md, Some(Icon::Plus), "Add skills…", add::open_add))
                    .child(ui::button(Variant::Ghost, ui::Size::Md, None, "Look in ~/.agents/skills", || {
                        store::go(store::Page::Target("global:agents".into()))
                    }))
                    .into_element()
            }
        }))
}

/// A cell of the list: made once, given other rows as it is reused, so all it shows is bound to
/// the row at its position.
fn list_row(rows: Memo<Vec<Row>>, at: Position) -> impl IntoElement {
    let row = computed(move || rows.with(|r| r.get(at.index()).cloned()));
    let is_header = move || matches!(row.get(), Some(Row::Header { .. }));
    view().child(when(is_header, move || header_row(row)).otherwise(move || skill_row(row)))
}

fn header_row(row: Memo<Option<Row>>) -> impl IntoElement {
    let field = move || match row.get() {
        Some(Row::Header { key, label, mono, count, collapsed, updates }) => (key, label, mono, count, collapsed, updates),
        _ => (String::new(), SharedString::default(), false, 0, false, false),
    };
    nsh_base::button()
        .on_press(move || {
            let key = field().0;
            global::<Collapsed>().update(|c| {
                if !c.0.remove(&key) {
                    c.0.insert(key);
                }
            });
        })
        .accessibility_label(move || {
            let (_, label, _, count, collapsed, _) = field();
            Some(SharedString::from(format!(
                "{label}, {count} skill{}, {}",
                if count == 1 { "" } else { "s" },
                if collapsed { "collapsed" } else { "expanded" }
            )))
        })
        .flex_row()
        .items_center()
        .gap_1p5()
        .h(px(28.0))
        .mt_1()
        .px_2()
        .rounded(move || theme().radius)
        .hover(|s| s.bg(move || theme().accent))
        .focus_visible(|s| s.outline(px(2.0)).outline_offset(px(-2.0)).outline_color(move || theme().ring))
        .child(dynamic(move || {
            icon(if field().4 { Icon::ChevronRight } else { Icon::ChevronDown }, 12.0)
                .faint()
                .into_element()
        }))
        .child(
            text(move || field().1)
                .caption()
                .muted()
                .flex_1()
                .number_of_lines(1)
                .style_with(move |s| {
                    if field().2 {
                        s.font_family(theme().font_mono.clone().unwrap_or("monospace".into()))
                    } else {
                        s
                    }
                }),
        )
        .child(when(move || field().5, || ui::dot(Tone::Warning)))
        .child(text(move || field().3.to_string()).caption().faint().tabular_nums())
}

fn skill_row(row: Memo<Option<Row>>) -> impl IntoElement {
    let field = move || match row.get() {
        Some(Row::Skill { name, description, links, update, problem, paused }) => {
            (name, description, links, update, problem, paused)
        }
        _ => (SharedString::default(), SharedString::default(), 0, false, false, false),
    };
    let selected = move || store::selected_skill().as_deref() == Some(field().0.as_ref());
    ui::row(selected, move || store::select_skill(Some(field().0.to_string())))
        .h(px(48.0))
        .pl(px(26.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_0p5()
                .child(text(move || field().0).body().medium().number_of_lines(1))
                .child(text(move || field().1).small().muted().number_of_lines(1)),
        )
        .child(
            view()
                .w(px(32.0))
                .flex_row()
                .items_center()
                .justify_end()
                .gap_1()
                .accessibility_elements_hidden(true)
                .child(icon(Icon::Link, 12.0).faint())
                .child(
                    text(move || field().2.to_string())
                        .small()
                        .tabular_nums()
                        .text_color(move || if field().2 == 0 { t::faint() } else { theme().muted_foreground }),
                ),
        )
        .child(
            view()
                .w(px(8.0))
                .items_center()
                .child(dynamic(move || {
                    let (_, _, _, update, problem, paused) = field();
                    if problem {
                        ui::dot(Tone::Danger).into_element()
                    } else if update {
                        ui::dot(Tone::Warning).into_element()
                    } else if paused {
                        icon(Icon::Pause, 8.0).faint().into_element()
                    } else {
                        view().into_element()
                    }
                })),
        )
}
