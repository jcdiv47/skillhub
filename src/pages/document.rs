//! A skill's files, read in place under its header: tabs for its files (or for SKILL.md and the
//! file open, with the rest in a picker), "Edit in <editor>", and the file. Markdown reads as a
//! document; other text shows in a read-only editor. Editing happens in the user's editor.

use std::path::{Path, PathBuf};

use nsh_base::{editor, text_view, theme};
use nsh_core::prelude::*;

use crate::core::{HubSkill, files as core_files, files::Contents, frontmatter};
use crate::store;
use crate::ui::{self, Icon, Type, theme as t};

/// The file the detail shows, relative to the skill.
#[derive(Clone, Debug, PartialEq)]
struct Shown(String);

impl Default for Shown {
    fn default() -> Self {
        Self("SKILL.md".into())
    }
}

/// The file shown (tracked).
pub fn shown() -> String {
    global::<Shown>().with(|s| s.0.clone())
}

/// Shows `rel`, a path relative to the skill.
pub fn show(rel: &str) {
    global::<Shown>().set(Shown(rel.to_owned()));
}

/// Opens the file shown of the skill in `dir` in the preferred editor, or in `app`.
pub fn edit(dir: &Path, app: Option<&'static str>) {
    store::open_in(&dir.join(untracked(shown)), app);
}

pub fn document(skill: Memo<Option<HubSkill>>) -> impl IntoElement {
    // Read again on each read of the hub (⌘R after editing in the editor): a new scan is a new
    // value, even when the files' count and size stay the same.
    let read = move || store::snapshot().map(|s| std::rc::Rc::as_ptr(&s) as usize);
    let version = move || Some((skill.get()?.dir, read()?));
    let tree = resource(version, |(dir, _): (PathBuf, usize), _| async move {
        blocking(move || core_files::list(&dir)).await.map_err(|e| e.to_string())
    });
    let entries = computed(move || tree.get().unwrap_or_default());
    let dir = move || skill.get_untracked().map(|k| k.dir);
    let file = move || Some((skill.get()?.dir.join(shown()), read()?));
    // The contents carry their path: while another file loads, the last one's stays the value,
    // and is not shown under the new tab.
    let contents = resource(file, |(path, _): (PathBuf, usize), _| async move {
        let read = path.clone();
        blocking(move || core_files::read(&read)).await.map(|c| (path, c)).map_err(|e| e.to_string())
    });

    view()
        .child(bar(entries, dir))
        .child(dynamic(move || {
            let name = shown();
            let want = skill.get().map(|k| k.dir.join(&name));
            let loaded = contents.get().filter(|(path, _)| Some(path) == want.as_ref()).map(|(_, c)| c);
            match loaded {
                None if contents.loading() => note("Reading…").into_element(),
                None => note(contents.error().unwrap_or_default()).into_element(),
                Some(Contents::Text(body)) if core_files::language(&name) == "markdown" => {
                    let body = frontmatter::parse_frontmatter(&body).body.trim().to_owned();
                    if body.is_empty() {
                        return note(format!("{name} has nothing after its frontmatter.")).into_element();
                    }
                    text_view()
                        .markdown(SharedString::from(body))
                        .selectable(true)
                        .gap_3()
                        .pt_5()
                        .max_w(px(680.0))
                        .text_size(px(t::size::BODY))
                        .line_height(px(20.0))
                        .text_color(move || theme().foreground)
                        .into_element()
                }
                Some(Contents::Text(body)) => view()
                    .pt_4()
                    .child(
                        editor()
                            .value(SharedString::from(body))
                            .language(core_files::language(&name))
                            .read_only(true)
                            .soft_wrap(true)
                            .line_numbers(true)
                            .active_line(false)
                            .scroll_beyond_last_line(nsh_base::EditorScrollBeyond::from(false))
                            .min_rows(1)
                            .max_rows(600)
                            .font_size(px(t::size::SMALL))
                            .line_height(px(20.0))
                            .accessibility_label(SharedString::from(name.clone())),
                    )
                    .into_element(),
                Some(Contents::Binary) => note(format!("{name} isn't text. Open it in its app.")).into_element(),
                Some(Contents::TooLarge(n)) => {
                    note(format!("{name} is too large to show here ({}). Edit it in your editor.", core_files::human_size(n)))
                        .into_element()
                }
                Some(Contents::Unreadable(e)) => note(format!("Couldn't read {name}: {e}")).into_element(),
            }
        }))
}

/// The tabs, the file picker when the files don't fit as tabs, and "Edit in <editor>".
fn bar(entries: Memo<Vec<core_files::FileEntry>>, dir: impl Fn() -> Option<PathBuf> + Copy + 'static) -> impl IntoElement {
    // The tabs: every file when they fit, else SKILL.md and the file open. A memo, so choosing
    // among tabs that stay keeps the same tab row and its underline slides.
    let tabs = computed(move || {
        entries.with(|all| {
            // SKILL.md, then the skill's own files, then those in its folders.
            let mut files: Vec<&core_files::FileEntry> = all.iter().filter(|f| !f.is_dir).collect();
            files.sort_by_key(|f| (f.rel != "SKILL.md", f.depth));
            if files.is_empty() || core_files::fits_as_tabs(&files) {
                let mut rels: Vec<String> = files.iter().map(|f| f.rel.clone()).collect();
                if rels.is_empty() {
                    rels.push("SKILL.md".into());
                }
                (rels, None)
            } else {
                let mut rels = vec!["SKILL.md".to_owned()];
                let open = shown();
                if open != "SKILL.md" {
                    rels.push(open);
                }
                (rels, Some(files.len()))
            }
        })
    });
    view()
        .flex_row()
        .items_center()
        .gap_4()
        .border_b_1()
        .border_color(move || theme().border)
        .child(
            view().flex_1().min_w(px(0.0)).flex_row().items_center().gap_4().child(dynamic(move || {
                let (rels, picker) = tabs.get();
                view()
                    .flex_row()
                    .flex_1()
                    .min_w(px(0.0))
                    .items_center()
                    .gap_4()
                    .child(ui::path_tabs(shown, rels, show, "Files"))
                    .child(picker.map(|n| file_picker(entries, n)))
                    .into_element()
            })),
        )
        .child(edit_button(dir))
}

/// "All N files": the whole tree in a menu.
fn file_picker(entries: Memo<Vec<core_files::FileEntry>>, count: usize) -> impl IntoElement {
    let open = signal(false);
    ui::dropdown(open, Some(320.0), ui::menu_trigger(None, format!("All {count} files"), open)).child(dynamic(move || {
        let current = shown();
        let rows = entries.with(|all| core_files::tree(all));
        view()
            .children(rows.into_iter().map(move |r| {
                if r.is_dir {
                    ui::tree_folder(r.label, r.depth).into_element()
                } else {
                    let rel = r.rel.clone();
                    ui::tree_item(r.label, r.depth, r.rel == current, move || show(&rel)).into_element()
                }
            }))
            .into_element()
    }))
}

/// "Edit in <editor>" opens the file shown; its menu picks the editor (and opens the file in
/// it), or opens the skill's folder in Terminal.
fn edit_button(dir: impl Fn() -> Option<PathBuf> + Copy + 'static) -> impl IntoElement {
    let label = move || match store::editor() {
        Some(e) => SharedString::from(format!("Edit in {}", e.label)),
        None => "Edit in editor".into(),
    };
    ui::split_button(
        Icon::Pencil,
        label,
        move || {
            if let Some(d) = dir() {
                edit(&d, None);
            }
        },
        "Choose an editor",
        move |menu| {
            menu.child(ui::menu_header("Edit files with"))
                .child(dynamic(move || {
                    let current = store::editor().map(|e| e.app);
                    view()
                        .children(store::editors().into_iter().map(move |e| {
                            let on = Some(e.app) == current;
                            ui::menu_item(e.label, on.then_some("mod+o"), on, move || {
                                if let Some(d) = dir() {
                                    edit(&d, Some(e.app));
                                }
                            })
                        }))
                        .into_element()
                }))
                .child(ui::separator())
                .child(ui::menu_item("Open folder in Terminal", None, false, move || {
                    if let Some(d) = dir() {
                        store::open_terminal(&d);
                    }
                }))
        },
    )
}

fn note(message: impl Into<SharedString>) -> impl IntoElement {
    view().pt_5().child(text(message.into()).body().muted())
}
