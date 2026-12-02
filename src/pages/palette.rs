//! The command palette (⌘K): every action, skill and place, by typing.

use nsh_base::{CommandEntry, CommandItem, command, theme};
use nsh_core::prelude::*;

use super::add;
use crate::store::{self, Page};
use crate::ui::{self, Icon, Type, icon, theme as t};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct PaletteOpen(bool);

pub fn open_palette() {
    global::<PaletteOpen>().set(PaletteOpen(true));
}

fn close() {
    global::<PaletteOpen>().set(PaletteOpen(false));
}

pub fn palette() -> impl IntoElement {
    ui::modal(move || global::<PaletteOpen>().get().0, "Commands", 600.0, close, palette_content)
}

fn items() -> Vec<CommandItem> {
    let Some(s) = store::snapshot() else { return Vec::new() };
    let mut out = vec![
        CommandItem::new("act:add", "Add skills…").group("Actions").shortcut("mod+n").keywords(["install", "npx"]),
        CommandItem::new("act:check", "Check for updates").group("Actions").shortcut("shift+mod+u"),
    ];
    let ups = untracked(store::updates).found.len();
    if ups > 0 {
        out.push(CommandItem::new("act:update-all", format!("Update all ({ups})")).group("Actions"));
    }
    out.push(CommandItem::new("act:matrix", "Open the link matrix").group("Actions").shortcut("mod+3"));
    out.push(CommandItem::new("act:project", "Add project…").group("Actions"));
    out.push(CommandItem::new("act:reload", "Read the hub again").group("Actions").shortcut("mod+r"));

    if let Some(name) = untracked(store::selected_skill).or_else(|| s.skills.first().map(|k| k.name.clone())) {
        out.push(CommandItem::new("act:open", format!("Open {name} in the editor")).group("This skill").shortcut("mod+o"));
        if untracked(|| store::update_for(&name)).is_some() {
            out.push(CommandItem::new(format!("update:{name}"), format!("Update {name}")).group("This skill"));
        }
        for target in &s.targets {
            let (verb, word) = if target.links(&name) { ("Unlink", "from") } else { ("Link", "into") };
            out.push(
                CommandItem::new(format!("link:{name}|{}", target.id), format!("{verb} {name} {word} {}", target.label()))
                    .group("This skill")
                    .keywords(["link", "unlink"]),
            );
        }
    }
    for k in &s.skills {
        out.push(
            CommandItem::new(format!("skill:{}", k.name), k.name.clone())
                .group("Skills")
                .keywords([k.description.clone(), k.group().unwrap_or("local").to_owned()]),
        );
    }
    for target in &s.targets {
        out.push(CommandItem::new(format!("place:{}", target.id), target.label()).group("Places"));
    }
    out
}

fn run(id: &str) {
    close();
    match id {
        "act:add" => add::open_add(),
        "act:check" => store::check_updates(),
        "act:update-all" => store::update_all(),
        "act:matrix" => store::go(Page::Matrix),
        "act:project" => store::add_project(),
        "act:reload" => store::reload(),
        "act:open" => {
            let s = store::snapshot_now();
            let name = store::selected_skill().or_else(|| s.as_ref()?.skills.first().map(|k| k.name.clone()));
            if let Some(k) = name.and_then(|n| s?.skill(&n).cloned()) {
                store::open_in(&k.dir, None);
            }
        }
        other => {
            if let Some(name) = other.strip_prefix("skill:") {
                store::open_skill(name);
            } else if let Some(id) = other.strip_prefix("place:") {
                store::go(Page::Target(id.to_owned()));
            } else if let Some(name) = other.strip_prefix("update:") {
                store::update(name);
            } else if let Some((name, target)) = other.strip_prefix("link:").and_then(|r| r.split_once('|')) {
                store::toggle_link(name, target);
            }
        }
    }
}

fn palette_content() -> impl IntoElement {
    command()
        .items(items)
        .placeholder("Type a command, a skill or a place")
        .accessibility_label("Commands")
        .auto_focus(true)
        .on_select(move |id: &SharedString| run(id))
        .on_cancel(close)
        .search_prefix(icon(Icon::Search, 16.0).muted())
        .search_bar_style(|s| {
            s.flex_row()
                .items_center()
                .gap_2p5()
                .h(px(52.0))
                .px_4()
                .border_b_1()
                .border_color(move || theme().border)
        })
        .search_style(|s| s.flex_1().text_size(px(t::size::LARGE)).text_color(move || theme().foreground))
        .list_style(|s| s.max_h(px(380.0)).p(px(6.0)))
        .item_class("group flex-row items-center gap-2.5 h-9 px-2.5 rounded-(--radius) hover:bg-accent focus:bg-primary-soft")
        .group_style(|s| s.px_2p5().pt_2p5().pb_1().text_size(px(t::size::CAPTION)).font_weight(FontWeight::SEMIBOLD).text_color(t::faint))
        .separator_style(|s| s.h(px(1.0)).my_1().bg(move || theme().border))
        .empty(view().p_6().items_center().child(text("Nothing matches.").body().muted()))
        .render_item(|entry: &CommandEntry| {
            let glyph = if entry.id.starts_with("skill:") {
                Icon::File
            } else if entry.id.starts_with("place:") {
                Icon::Folder
            } else if entry.id.starts_with("link:") {
                Icon::Link
            } else if entry.id.contains("update") || entry.id == "act:check" {
                Icon::Updates
            } else {
                Icon::Command
            };
            view()
                .w_full()
                .flex_row()
                .items_center()
                .gap_2p5()
                .child(icon(glyph, 15.0).muted())
                .child(text(entry.label.clone()).body().flex_1().number_of_lines(1))
                .child(entry.shortcut_label.clone().map(|k| text(k).small().faint()))
        })
        .footer(
            view()
                .flex_row()
                .items_center()
                .gap_4()
                .h(px(36.0))
                .px_4()
                .border_t_1()
                .border_color(move || theme().border)
                .bg(t::code)
                .child(text("↑↓ Move").caption().muted())
                .child(text("↵ Run").caption().muted())
                .child(text("esc Close").caption().muted()),
        )
}
