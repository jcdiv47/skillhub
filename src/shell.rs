//! The window: the app's own title bar, the sidebar, the page beside it, and what floats over
//! them (the add dialog, toasts). The keyboard's commands are bound here.

use nsh_base::theme;
use nsh_core::{
    desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes},
    element::desktop::{current_window, window as app_window},
    geometry::size,
    prelude::*,
};

use crate::core::{Agent, TargetKind};
use crate::pages::{add, library, matrix, palette, source, target, updates};
use crate::store::{self, Page};
use crate::ui::{self, Icon, Tone, Type, icon, theme as t};

/// The height of every pane's top band, under which the window's controls sit.
pub const BAR: f32 = 52.0;

pub fn shell() -> impl IntoElement {
    app_window()
        .id("main")
        .default_size(size(px(1280.0), px(800.0)))
        .restore_bounds(true)
        .content(window_content)
}

/// The window's own title bar: the system's is hidden, its controls sit in the sidebar's top
/// band, and every pane's top band drags the window.
fn window_attributes() -> WindowAttributes {
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(BAR));
    let mut attributes = WindowAttributes::default();
    attributes.title = Some("SkillHub".into());
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(size(px(880.0), px(560.0))));
    attributes
}

fn window_content() -> impl IntoElement {
    current_window().set(window_attributes());
    keys();
    // Checks for updates once a day, after the first read of the hub.
    effect(move || {
        let ready = store::snapshot().is_some();
        let stale = untracked(store::last_check).is_none_or(|at| crate::core::now_ms().saturating_sub(at) > 86_400_000);
        if ready && stale && untracked(|| !store::updates().checked) {
            untracked(store::check_updates);
        }
    });
    view()
        .flex_1()
        .flex_row()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .child(sidebar())
        .child(
            view().flex_1().min_w(px(0.0)).child(dynamic(move || {
                match store::page() {
                    Page::Library => untracked(library::library).into_element(),
                    Page::Updates => untracked(updates::updates_page).into_element(),
                    Page::Matrix => untracked(matrix::matrix_page).into_element(),
                    Page::Target(id) => untracked(|| target::target_page(id.clone())).key(format!("target-{id}")).into_element(),
                }
            })),
        )
        .child(add::add_dialog())
        .child(source::source_dialog())
        .child(palette::palette())
        .child(ui::toast_host())
}

/// The commands the keyboard reaches, one owner each.
fn keys() {
    on_key("mod+n", |_| add::open_add());
    on_key("mod+k", |_| palette::open_palette());
    on_key("mod+r", |_| store::reload());
    on_key("mod+1", |_| store::go(Page::Library));
    on_key("mod+2", |_| store::go(Page::Updates));
    on_key("mod+3", |_| store::go(Page::Matrix));
    on_key("shift+mod+u", |_| store::check_updates());
    on_key("mod+o", |_| {
        if let Some(skill) = store::selected_skill().and_then(|n| store::snapshot_now()?.skill(&n).cloned()) {
            store::open_in(&skill.dir, None);
        }
    });
}

// ── The sidebar ────────────────────────────────────────────────────────────────────────────

fn sidebar() -> impl IntoElement {
    view()
        .w(px(224.0))
        .flex_shrink_0()
        .bg(move || theme().sidebar)
        .border_r_1()
        .border_color(move || theme().border)
        .child(view().h(px(BAR)).flex_shrink_0().window_drag(true))
        .child(
            scroll().flex_1().child(
                view()
                    .px_2()
                    .pb_3()
                    .gap_4()
                    .child(library_group())
                    .child(global_group())
                    .child(project_group()),
            ),
        )
        .child(hub_footer())
}

/// A row of the sidebar: a fixed slot for the glyph, the name, a fixed lane for the count.
fn nav_row(
    leading: impl IntoElement,
    label: impl IntoReactive<SharedString>,
    count: impl IntoElement,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    ui::row(selected, on_press)
        .h(px(28.0))
        .child(view().w(px(16.0)).items_center().flex_shrink_0().child(leading))
        .child(text(label).body().flex_1().number_of_lines(1).style_with(move |s| {
            s.font_weight(if selected() { FontWeight::MEDIUM } else { FontWeight::NORMAL })
        }))
        .child(view().min_w(px(24.0)).flex_row().items_center().justify_end().gap_1().child(count))
}

fn count_text(n: impl Fn() -> usize + 'static) -> impl IntoElement {
    text(move || match n() {
        0 => SharedString::default(),
        n => n.to_string().into(),
    })
    .small()
    .muted()
    .tabular_nums()
}

fn group(title: &'static str, rows: impl IntoElement) -> impl IntoElement {
    view()
        .gap(px(1.0))
        .child(
            view()
                .h(px(24.0))
                .justify_center()
                .px_2()
                .child(text(title).caption().semibold().faint().role(AccessibilityRole::Header)),
        )
        .child(rows)
}

fn page_glyph(glyph: Icon, page: Page) -> impl IntoElement {
    let on = move || store::page() == page;
    icon(glyph, 16.0).text_color(move || if on() { theme().primary } else { theme().muted_foreground })
}

fn library_group() -> impl IntoElement {
    let skills = move || store::snapshot().map_or(0, |s| s.skills.len());
    let ups = move || store::updates().found.len();
    let broken = move || store::snapshot().map_or(0, |s| s.broken_count());
    view()
        .gap(px(1.0))
        .child(nav_row(
            page_glyph(Icon::Library, Page::Library),
            "All skills",
            count_text(skills),
            || store::page() == Page::Library,
            || store::go(Page::Library),
        ))
        .child(nav_row(
            page_glyph(Icon::Updates, Page::Updates),
            "Updates",
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(text(move || match ups() {
                    0 => SharedString::default(),
                    n => n.to_string().into(),
                })
                .small()
                .semibold()
                .text_color(t::warning)
                .tabular_nums()),
            || store::page() == Page::Updates,
            || store::go(Page::Updates),
        ))
        .child(nav_row(
            page_glyph(Icon::Grid, Page::Matrix),
            "Link matrix",
            when(move || broken() > 0, move || {
                view()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(ui::dot(Tone::Danger))
                    .child(text(move || broken().to_string()).small().text_color(move || theme().destructive).tabular_nums())
                    .accessibility_elements_hidden(false)
                    .label(move || SharedString::from(format!("{} broken links", broken())))
            }),
            || store::page() == Page::Matrix,
            || store::go(Page::Matrix),
        ))
}

fn monogram(agent: Agent) -> impl IntoElement {
    let letter = match agent {
        Agent::Claude => "C",
        Agent::Agents => "A",
        Agent::Codex => "X",
        Agent::Pi => "π",
    };
    view()
        .size(px(16.0))
        .items_center()
        .justify_center()
        .rounded(t::radius_sm)
        .bg(move || theme().muted)
        .border_1()
        .border_color(move || theme().border)
        .child(text(letter).text_size(px(9.0)).font_weight(FontWeight::BOLD).muted())
}

fn target_row(id: String, leading: AnyElement, label: SharedString) -> impl IntoElement {
    let id2 = id.clone();
    let id3 = id.clone();
    let count = computed(move || {
        store::snapshot()
            .and_then(|s| s.target(&id2).map(|t| (t.linked_count(), t.has_broken())))
            .unwrap_or((0, false))
    });
    let page = Page::Target(id.clone());
    let page2 = page.clone();
    let on = computed(move || store::page() == page);
    nav_row(
        leading,
        label,
        view()
            .flex_row()
            .items_center()
            .gap_1()
            .child(when(move || count.get().1, || ui::dot(Tone::Danger)))
            .child(count_text(move || count.get().0)),
        move || on.get(),
        move || store::go(page2.clone()),
    )
    .key(id3)
}

fn global_group() -> impl IntoElement {
    group(
        "Global",
        view().gap(px(1.0)).children(Agent::ALL.iter().map(|&agent| {
            target_row(
                format!("global:{}", agent.id()),
                monogram(agent).into_element(),
                agent.label().into(),
            )
        })),
    )
}

fn project_group() -> impl IntoElement {
    let projects = move || {
        store::snapshot()
            .map(|s| {
                s.targets
                    .iter()
                    .filter_map(|t| match &t.kind {
                        TargetKind::Project { .. } => Some((t.id.clone(), SharedString::from(t.label()))),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    group(
        "Projects",
        view()
            .gap(px(1.0))
            .child(each(
                projects,
                |(id, _): &(String, SharedString)| id.clone(),
                |row, _| {
                    let (id, label) = row.get_untracked();
                    let page = Page::Target(id.clone());
                    target_row(
                        id,
                        icon(Icon::Folder, 16.0)
                            .text_color(move || if store::page() == page { theme().primary } else { theme().muted_foreground })
                            .into_element(),
                        label,
                    )
                },
            ))
            .child(nav_row(
                icon(Icon::Plus, 16.0).faint(),
                "Add project…",
                view(),
                || false,
                store::add_project,
            )),
    )
}

fn hub_footer() -> impl IntoElement {
    let places = store::places();
    let path = SharedString::from(places.tilde(&places.store()));
    let checked = move || match store::last_check() {
        None => SharedString::from("Not checked for updates yet"),
        Some(at) => format!("Checked {}", ago(at)).into(),
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .mx_2()
        .mb_2()
        .px_2()
        .pt_2()
        .border_t_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_0p5()
                .child(text("Hub store").small().medium())
                .child(text(path).caption().mono().muted().number_of_lines(1))
                .child(text(checked).caption().faint()),
        )
        .child(ui::icon_button(Icon::Refresh, ui::Size::Sm, "Check for updates", store::check_updates))
}

/// How long ago `ms` was, as people say it.
pub fn ago(ms: u64) -> String {
    let secs = crate::core::now_ms().saturating_sub(ms) / 1000;
    match secs {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86_400 => format!("{} h ago", secs / 3600),
        _ => format!("{} days ago", secs / 86_400),
    }
}

/// A day as people read it: "Jul 18".
pub fn day(ms: u64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    // Days since 1970 to a civil date (Howard Hinnant's algorithm).
    let z = (ms / 86_400_000) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{} {d}", MONTHS[(m - 1) as usize])
}
