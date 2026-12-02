//! A skill's files: the tree, and the chosen file with syntax colors, read-only. Editing happens
//! in the user's editor.

use std::path::PathBuf;

use nsh_base::{editor, text_view, theme};
use nsh_core::prelude::*;

use crate::core::{HubSkill, files as core_files, files::Contents, frontmatter};
use crate::store;
use crate::ui::{self, Icon, Tone, Type, icon, theme as t};

/// How the chosen file shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Source,
    Preview,
}

pub fn files(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    let dir = move || skill.get().map(|k| k.dir);
    let name = move || skill.get().map(|k| k.name).unwrap_or_default();
    let tree = resource(dir, |dir, _| async move {
        blocking(move || core_files::list(&dir)).await.map_err(|e| e.to_string())
    });
    let chosen = signal(Some(String::from("SKILL.md")));
    let mode = signal(Mode::Source);
    let chosen_path = move || {
        let rel = chosen.get()?;
        Some(dir()?.join(rel))
    };
    let contents = resource(chosen_path, |path: PathBuf, _| async move {
        blocking(move || core_files::read(&path)).await.map_err(|e| e.to_string())
    });
    let changed = move || store::changed_files(&name());

    view()
        .flex_row()
        .h(px(560.0))
        .rounded(t::radius_lg)
        .overflow_hidden()
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().popover)
        .child(
            scroll()
                .w(px(200.0))
                .flex_shrink_0()
                .bg(t::code)
                .border_r_1()
                .border_color(move || theme().border)
                .child(
                    view()
                        .p(px(6.0))
                        .gap(px(1.0))
                        .role(AccessibilityRole::List)
                        .label("Files")
                        .child(dynamic(move || {
                            let entries = tree.get().unwrap_or_default();
                            let changed = changed();
                            view()
                                .gap(px(1.0))
                                .children(entries.into_iter().map(move |f| {
                                    let rel = f.rel.clone();
                                    let is_changed = changed.contains_key(&f.rel);
                                    tree_row(f, chosen, is_changed, move || {
                                        chosen.set(Some(rel.clone()));
                                    })
                                }))
                                .into_element()
                        })),
                ),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    view()
                        .h(px(40.0))
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .pl_4()
                        .pr_2()
                        .border_b_1()
                        .border_color(move || theme().border)
                        .child(
                            text(move || SharedString::from(format!("{}/{}", name(), chosen.get().unwrap_or_default())))
                                .small()
                                .mono()
                                .number_of_lines(1)
                                .flex_shrink(1.0),
                        )
                        .child(when(
                            move || chosen.get().is_some_and(|c| changed().contains_key(&c)),
                            || ui::tag(Tone::Warning, "Changed upstream"),
                        ))
                        .child(view().flex_1())
                        .child(when(
                            move || chosen.get().is_some_and(|c| core_files::language(&c) == "markdown"),
                            move || {
                                ui::segmented(
                                    move || mode.get(),
                                    vec![(Mode::Source, "Source".into(), None), (Mode::Preview, "Preview".into(), None)],
                                    move |m| mode.set(m),
                                    "View",
                                )
                            },
                        ))
                        .child(ui::icon_button(Icon::Copy, ui::Size::Sm, "Copy path", move || {
                            if let Some(p) = chosen_path() {
                                store::copy(p.display().to_string(), "the path");
                            }
                        }))
                        .child(ui::icon_button(Icon::External, ui::Size::Sm, "Open file in editor", move || {
                            if let Some(p) = chosen_path() {
                                store::open_in(&p, None);
                            }
                        })),
                )
                .child(view().flex_1().child(dynamic(move || {
                    let file = chosen.get().unwrap_or_default();
                    let preview = mode.get() == Mode::Preview && core_files::language(&file) == "markdown";
                    match contents.get() {
                        None if contents.loading() => note("Reading…").into_element(),
                        None => note(contents.error().unwrap_or_else(|| "Pick a file.".into())).into_element(),
                        Some(Contents::Text(text)) if preview => {
                            let body = frontmatter::parse_frontmatter(&text).body;
                            scroll()
                                .flex_1()
                                .child(
                                    text_view()
                                        .markdown(SharedString::from(body))
                                        .selectable(true)
                                        .gap_3()
                                        .p_5()
                                        .text_size(px(t::size::BODY))
                                        .line_height(px(20.0))
                                        .text_color(move || theme().foreground),
                                )
                                .into_element()
                        }
                        Some(Contents::Text(text)) => editor()
                            .value(SharedString::from(text))
                            .language(core_files::language(&file))
                            .read_only(true)
                            .soft_wrap(true)
                            .line_numbers(true)
                            .folding(true)
                            .font_size(px(t::size::SMALL))
                            .line_height(px(20.0))
                            .accessibility_label(SharedString::from(file.clone()))
                            .flex_1()
                            .into_element(),
                        Some(Contents::Binary) => note("A binary file. Open it in its app.").into_element(),
                        Some(Contents::TooLarge(n)) => {
                            note(format!("Too large to show here ({}). Open it in your editor.", core_files::human_size(n))).into_element()
                        }
                        Some(Contents::Unreadable(e)) => note(format!("Couldn't read it: {e}")).into_element(),
                    }
                }))),
        )
}

fn note(message: impl Into<SharedString>) -> impl IntoElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .p_6()
        .child(text(message.into()).body().muted().text_center())
}

fn tree_row(
    f: core_files::FileEntry,
    chosen: Signal<Option<String>>,
    changed: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let rel = f.rel.clone();
    let selected = computed(move || chosen.get().as_deref() == Some(rel.as_str()));
    let is_dir = f.is_dir;
    nsh_base::button()
        .on_press(move || {
            if !is_dir {
                on_press();
            }
        })
        .selected(selected)
        .disabled(is_dir)
        .flex_row()
        .items_center()
        .gap_1p5()
        .h(px(26.0))
        .pl(px(8.0 + 16.0 * f.depth as f32))
        .pr_2()
        .rounded(t::radius_sm)
        .hover(|s| s.bg(move || theme().accent))
        .selected_style(|s| s.bg(t::primary_soft))
        .focus_visible(|s| s.outline(px(2.0)).outline_offset(px(-2.0)).outline_color(move || theme().ring))
        .child(
            icon(if f.is_dir { Icon::Folder } else { Icon::File }, 14.0)
                .text_color(move || if selected.get() { theme().primary } else { theme().muted_foreground }),
        )
        .child(
            text(f.name().to_owned())
                .small()
                .flex_1()
                .number_of_lines(1)
                .text_color(move || theme().foreground),
        )
        .child(changed.then(|| ui::dot(Tone::Warning).label("Changed upstream")))
}
