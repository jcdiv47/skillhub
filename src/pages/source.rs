//! Setting where a skill comes from: a GitHub repository, and the skill's folder in it. A skill
//! with a source is checked for updates and can be reinstalled.

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::store;
use crate::ui::{self, Type, Variant, theme as t};

/// The skill whose source the dialog sets, while it is open.
#[derive(Clone, Debug, Default, PartialEq)]
struct SourceOpen(Option<String>);

/// Opens the dialog for `skill`.
pub fn open_source(skill: &str) {
    global::<SourceOpen>().set(SourceOpen(Some(skill.to_owned())));
}

fn close() {
    global::<SourceOpen>().set(SourceOpen(None));
}

pub fn source_dialog() -> impl IntoElement {
    ui::modal(move || global::<SourceOpen>().with(|o| o.0.is_some()), "Set source", 480.0, close, source_content)
}

fn source_content() -> impl IntoElement {
    let name = untracked(|| global::<SourceOpen>().get().0).unwrap_or_default();
    // Starts from the source it has, when that is a GitHub one.
    let current = store::snapshot_now()
        .and_then(|s| s.skill(&name).and_then(|k| k.source.clone()))
        .filter(|s| s.github_repo().is_some());
    let repo = signal(current.as_ref().and_then(|s| s.github_repo()).unwrap_or_default());
    let folder = signal(current.as_ref().and_then(|s| s.skill_dir()).unwrap_or_default());
    let error = signal(None::<String>);
    let key = format!("source:{name}");
    let busy = computed(move || store::busy(&key));
    // A signal, so `save` is `Copy` and every control can hold it.
    let n = signal(name.clone());
    let save = move || {
        if repo.with_untracked(|r| r.trim().is_empty()) || busy.get_untracked() {
            return;
        }
        error.set(None);
        // The check may end after this dialog closed (and another opened): it answers only
        // while this dialog lives.
        store::set_source(
            &n.get_untracked(),
            &repo.get_untracked(),
            &folder.get_untracked(),
            move |e| {
                error.try_set(Some(e));
            },
            move || {
                if error.try_get().is_some() {
                    close();
                }
            },
        );
    };

    view()
        .child(
            view()
                .gap_1()
                .p_5()
                .pb_4()
                .child(text(format!("Source of {name}")).large().semibold().role(AccessibilityRole::Header))
                .child(
                    text("SkillHub checks this folder on GitHub for new versions, and installs from it when you update.")
                        .small()
                        .muted(),
                ),
        )
        .child(
            view()
                .gap_4()
                .px_5()
                .pb_5()
                .child(
                    view()
                        .gap_1p5()
                        .child(text("Repository").small().medium())
                        .child(
                            ui::field(repo, "owner/repo or a GitHub URL")
                                .auto_focus(true)
                                .label("Repository")
                                .on_submit(move |_: &str| save())
                                .h(px(36.0))
                                .mono()
                                .small(),
                        ),
                )
                .child(
                    view()
                        .gap_1p5()
                        .child(text("Folder").small().medium())
                        .child(
                            ui::field(folder, "skills/my-skill")
                                .label("Folder")
                                .on_submit(move |_: &str| save())
                                .h(px(36.0))
                                .mono()
                                .small(),
                        )
                        .child(dynamic(move || {
                            if let Some(e) = error.get() {
                                return text(e)
                                    .caption()
                                    .text_color(move || theme().destructive)
                                    .role(AccessibilityRole::Alert)
                                    .into_element();
                            }
                            text(format!("Leave it empty to use the folder named {name} that has a SKILL.md."))
                                .caption()
                                .muted()
                                .into_element()
                        })),
                ),
        )
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap_2()
                .py_3()
                .px_4()
                .border_t_1()
                .border_color(move || theme().border)
                .bg(t::code)
                .child(ui::button(Variant::Default, ui::Size::Md, None, "Cancel", close))
                .child(
                    ui::button(
                        Variant::Primary,
                        ui::Size::Md,
                        None,
                        move || SharedString::from(if busy.get() { "Looking…" } else { "Save" }),
                        save,
                    )
                    .disabled(move || busy.get() || repo.with(|r| r.trim().is_empty())),
                ),
        )
}
