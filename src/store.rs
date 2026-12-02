//! The app's state and the commands that change it. Pages read the state through these
//! functions and call the commands; nothing else writes it. Disk work runs off the UI thread,
//! then the hub is read again.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use nsh_base::alert_dialog;
use nsh_core::{file_dialog::OpenDialog, prelude::*};

use crate::core::{
    self, Config, Entry, Places, Snapshot, config::HistoryEntry, editors::{self, Editor}, install::{self, Listed, Request},
    ops, scan::scan, updates::{self, Update},
};
use crate::ui::{Tone, notify};

// ── Where things are ───────────────────────────────────────────────────────────────────────

#[derive(Clone, Default, PartialEq)]
struct PlacesState(Option<Places>);

/// Where the hub and the home folder are.
pub fn places() -> Places {
    global::<PlacesState>()
        .with_untracked(|p| p.0.clone())
        .unwrap_or_else(Places::from_env)
}

/// The app root's owner: work the user started runs under it, so closing the dialog or
/// leaving the page that started it doesn't cancel it.
#[derive(Clone, Default)]
struct AppOwner(Option<Owner>);

impl PartialEq for AppOwner {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

/// Starts `future` under the app's root, to run to its end.
fn spawn_app(future: impl std::future::Future<Output = ()> + 'static) {
    match global::<AppOwner>().with_untracked(|o| o.0) {
        Some(owner) => {
            drop(owner.run(move || spawn(future)));
        }
        None => {
            drop(spawn(future));
        }
    }
}

// ── What is on disk ────────────────────────────────────────────────────────────────────────

/// The last scan. Compared by identity: a new scan is a new value.
#[derive(Clone, Default)]
struct Data(Option<Rc<Snapshot>>);

impl PartialEq for Data {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b) || a == b,
            (None, None) => true,
            _ => false,
        }
    }
}

fn data() -> Signal<Data> {
    global::<Data>()
}

/// The hub and every target as last read (tracked), `None` before the first read.
pub fn snapshot() -> Option<Rc<Snapshot>> {
    data().with(|d| d.0.clone())
}

/// The last read, untracked.
pub fn snapshot_now() -> Option<Rc<Snapshot>> {
    data().with_untracked(|d| d.0.clone())
}

/// The hub's settings as last read.
#[derive(Clone, Default, PartialEq)]
struct ConfigState(Config);

fn config_state() -> Signal<ConfigState> {
    global::<ConfigState>()
}

/// The hub's settings (tracked).
pub fn config() -> Config {
    config_state().with(|c| c.0.clone())
}

/// Reads the hub and the targets again.
pub fn reload() {
    reload_then(|| {});
}

/// Reads the hub and the targets again, then calls `after`.
fn reload_then(after: impl FnOnce() + 'static) {
    let p = places();
    spawn_app(async move {
        let p2 = p.clone();
        let read = blocking(move || (scan(&p2), Config::load(&p2.hub))).await;
        match read {
            Ok((snapshot, config)) => {
                batch(|| {
                // Show what the last check found that still applies: an update drops out once
                // its skill reaches the newer version, and comes back when undone. A check saves
                // what it found before it reloads, so this never loses its results.
                if !updates_state().with_untracked(|u| u.checking) {
                    let found = updates::still_pending(config.found.clone(), &snapshot);
                    updates_state().update(|u| u.found = found);
                }
                // Keep a skill selected: the first, when none is or the one selected left.
                let selected = global::<Selected>().with_untracked(|s| s.0.clone());
                if selected.as_deref().is_none_or(|n| snapshot.skill(n).is_none()) {
                    global::<Selected>().set(Selected(snapshot.skills.first().map(|k| k.name.clone())));
                }
                data().set(Data(Some(Rc::new(snapshot))));
                config_state().set(ConfigState(config));
                });
                after();
            }
            Err(e) => notify(format!("Couldn't read the hub: {e}"), Tone::Danger),
        }
    });
}

/// Starts the app's state: where the hub is, a first read, the editors there are.
pub fn start(places: Places) {
    global::<AppOwner>().set(AppOwner(Some(Owner::current())));
    global::<PlacesState>().set(PlacesState(Some(places.clone())));
    // A page to open on, for screenshots and trying a page: `updates`, `matrix`, `add`, `palette`,
    // `target:<id>`, `skill:<name>`.
    match std::env::var("SKILLHUB_PAGE").ok().as_deref() {
        Some("updates") => go(Page::Updates),
        Some("matrix") => go(Page::Matrix),
        Some("add") => crate::pages::add::open_add(),
        Some("palette") => crate::pages::palette::open_palette(),
        Some(other) if other.starts_with("target:") => go(Page::Target(other["target:".len()..].to_owned())),
        Some(other) if other.starts_with("skill:") => select_skill(Some(other["skill:".len()..].to_owned())),
        _ => {}
    }
    reload();
    let home = places.home.clone();
    spawn_app(async move {
        if let Ok(found) = blocking(move || editors::installed(&home)).await {
            global::<Editors>().set(Editors(found));
        }
    });
}

// ── Where the user is ──────────────────────────────────────────────────────────────────────

/// What the content pane shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Library,
    Updates,
    Matrix,
    /// A target's page, by id.
    Target(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PageState(Page);

pub fn page() -> Page {
    global::<PageState>().with(|p| p.0.clone())
}

pub fn go(to: Page) {
    global::<PageState>().set(PageState(to));
}

/// The skill the library shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Selected(Option<String>);

pub fn selected_skill() -> Option<String> {
    global::<Selected>().with(|s| s.0.clone())
}

pub fn select_skill(name: Option<String>) {
    global::<Selected>().set(Selected(name));
}

/// Shows a skill in the library.
pub fn open_skill(name: &str) {
    batch(|| {
        select_skill(Some(name.to_owned()));
        go(Page::Library);
    });
}

// ── Work in progress ───────────────────────────────────────────────────────────────────────

/// What is running, by key (`link:<skill>:<target>`, `update:<skill>`, `install`, …).
#[derive(Clone, Debug, Default, PartialEq)]
struct Busy(BTreeSet<String>);

pub fn busy(key: &str) -> bool {
    global::<Busy>().with(|b| b.0.contains(key))
}

fn set_busy(key: &str, on: bool) {
    global::<Busy>().update(|b| {
        if on {
            b.0.insert(key.to_owned());
        } else {
            b.0.remove(key);
        }
    });
}

/// Waits for the hub's other installs, updates and undos to finish. They each run the CLI or
/// rewrite the hub's lock file, so two at once lose each other's changes: "Update all" runs
/// them one after another.
fn one_hub_job() -> std::sync::MutexGuard<'static, ()> {
    static HUB: std::sync::Mutex<()> = std::sync::Mutex::new(());
    HUB.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs disk work for `key` off the UI thread, then reads the hub again. A key already running
/// starts nothing.
fn work<T: Send + 'static>(
    key: String,
    job: impl FnOnce(Places) -> Result<T, String> + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    if busy(&key) {
        return;
    }
    set_busy(&key, true);
    let p = places();
    spawn_app(async move {
        let result = blocking(move || job(p)).await.map_err(|e| e.to_string()).and_then(|r| r);
        set_busy(&key, false);
        match result {
            Ok(value) => done(value),
            Err(e) => notify(e, Tone::Danger),
        }
        reload();
    });
}

// ── Links ──────────────────────────────────────────────────────────────────────────────────

fn find_target(id: &str) -> Option<core::Target> {
    snapshot_now().and_then(|s| s.target(id).cloned())
}

/// Links the hub skill `skill` into the target `target`.
pub fn link(skill: &str, target: &str) {
    let Some(t) = find_target(target) else { return };
    let skill = skill.to_owned();
    work(
        format!("link:{skill}:{target}"),
        move |p| ops::link(&p.store(), &skill, &t.link_dir).map(|_| ()).map_err(|e| e.to_string()),
        |_| {},
    );
}

/// Removes the target's links into the hub skill `skill`.
pub fn unlink(skill: &str, target: &str) {
    let Some(t) = find_target(target) else { return };
    let paths: Vec<PathBuf> = t
        .entries
        .iter()
        .filter(|e| matches!(&e.state, core::EntryState::Linked { skill: s } if s == skill))
        .map(|e| e.path.clone())
        .collect();
    work(
        format!("link:{skill}:{target}"),
        move |p| {
            for path in paths {
                ops::unlink(&path, &p.store()).map_err(|e| e.to_string())?;
            }
            Ok(())
        },
        |_| {},
    );
}

/// Links or unlinks, whichever the target doesn't have.
pub fn toggle_link(skill: &str, target: &str) {
    match find_target(target) {
        Some(t) if t.links(skill) => unlink(skill, target),
        Some(_) => link(skill, target),
        None => {}
    }
}

/// Applies the matrix's changes: (skill, target, link) each.
pub fn apply_links(changes: Vec<(String, String, bool)>) {
    let Some(s) = snapshot_now() else { return };
    let jobs: Vec<(String, PathBuf, Vec<PathBuf>, bool)> = changes
        .into_iter()
        .filter_map(|(skill, target, on)| {
            let t = s.target(&target)?;
            let links = t
                .entries
                .iter()
                .filter(|e| matches!(&e.state, core::EntryState::Linked { skill: s } if *s == skill))
                .map(|e| e.path.clone())
                .collect();
            Some((skill, t.link_dir.clone(), links, on))
        })
        .collect();
    let n = jobs.len();
    work(
        "matrix".into(),
        move |p| {
            let mut errors = Vec::new();
            for (skill, dir, links, on) in jobs {
                let r = if on {
                    ops::link(&p.store(), &skill, &dir).map(|_| ())
                } else {
                    links.iter().try_for_each(|l| ops::unlink(l, &p.store()))
                };
                if let Err(e) = r {
                    errors.push(e.to_string());
                }
            }
            if errors.is_empty() { Ok(()) } else { Err(errors.join(" ")) }
        },
        move |_| notify(format!("Applied {n} link change{}.", if n == 1 { "" } else { "s" }), Tone::Primary),
    );
}

/// Moves a skill the hub doesn't manage into it, leaving a link where it was.
pub fn adopt(entry: &Entry) {
    let entry = entry.clone();
    let name = entry.name.clone();
    work(
        format!("adopt:{}", entry.path.display()),
        move |p| ops::adopt(&p, &entry).map_err(|e| e.to_string()),
        move |_| notify(format!("{name} is in the hub now."), Tone::Primary),
    );
}

/// Adopts several, one after another.
pub fn adopt_all(entries: Vec<Entry>) {
    let n = entries.len();
    work(
        "adopt-all".into(),
        move |p| {
            let errors: Vec<String> = entries
                .iter()
                .filter_map(|e| ops::adopt(&p, e).err().map(|e| e.to_string()))
                .collect();
            if errors.is_empty() { Ok(()) } else { Err(errors.join(" ")) }
        },
        move |_| notify(format!("Adopted {n} skills."), Tone::Primary),
    );
}

/// Points a broken link at the hub's skill of its name.
pub fn repair(entry: &Entry) {
    let entry = entry.clone();
    work(
        format!("repair:{}", entry.path.display()),
        move |p| ops::repair(&entry, &p.store()).map_err(|e| e.to_string()),
        |_| {},
    );
}

/// Removes a link (one into the hub, or a broken one).
pub fn remove_link(entry: &Entry) {
    let path = entry.path.clone();
    work(
        format!("unlink:{}", path.display()),
        move |p| ops::unlink(&path, &p.store()).map_err(|e| e.to_string()),
        |_| {},
    );
}

// ── Projects ───────────────────────────────────────────────────────────────────────────────

/// Asks for a project folder and adds it.
pub fn add_project() {
    let picked = pick_paths(OpenDialog::folders().button_label("Add Project"));
    spawn_app(async move {
        match picked.await {
            Ok(Some(paths)) => {
                let Some(root) = paths.into_iter().next() else { return };
                let id = core::scan::project_id(&root);
                work(
                    "projects".into(),
                    move |p| {
                        Config::edit(&p.hub, |c| {
                            if !c.projects.contains(&root) {
                                c.projects.push(root.clone());
                            }
                        })
                        .map_err(|e| e.to_string())
                    },
                    move |_| go(Page::Target(id)),
                );
            }
            Ok(None) => {}
            Err(e) => notify(format!("No folder dialog here: {e}"), Tone::Danger),
        }
    });
}

/// Stops showing a project. Its folders and links stay as they are.
pub fn remove_project(root: &Path) {
    let root = root.to_path_buf();
    work(
        "projects".into(),
        move |p| Config::edit(&p.hub, |c| c.projects.retain(|r| *r != root)).map_err(|e| e.to_string()),
        |_| go(Page::Library),
    );
}

// ── Installing ─────────────────────────────────────────────────────────────────────────────

fn npx(p: &Places) -> Result<install::Npx, String> {
    install::find_npx(&p.home).ok_or_else(|| {
        "Couldn't find npx. Install Node.js (it comes with npx), then try again.".to_owned()
    })
}

/// The skills a package offers, from the CLI's `--list`.
pub async fn list_package(package: String) -> Result<Vec<Listed>, String> {
    let p = places();
    blocking(move || {
        let npx = npx(&p)?;
        let run = install::run(&npx, &install::list_args(&package), &p.hub)?;
        let listed = install::parse_list(&run.stdout);
        if listed.is_empty() {
            Err(match install::last_lines(&format!("{}\n{}", run.stdout, run.stderr)) {
                l if l.is_empty() => format!("No skills found in {package}."),
                l => l,
            })
        } else {
            Ok(listed)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Installs `skills` of the request's package into the hub, then links them into `targets`
/// and remembers those as the next default.
pub fn install(request: Request, skills: Vec<String>, targets: Vec<String>, done: impl FnOnce() + 'static) {
    let Some(s) = snapshot_now() else { return };
    let dirs: Vec<PathBuf> = targets
        .iter()
        .filter_map(|id| s.target(id).map(|t| t.link_dir.clone()))
        .collect();
    let n = skills.len();
    work(
        "install".into(),
        move |p| {
            let _one = one_hub_job();
            let npx = npx(&p)?;
            let run = install::run(&npx, &install::install_args(&request.package, &skills), &p.hub)?;
            let report = install::parse_report(&run.stdout).map_err(|e| {
                if e.is_empty() { install::last_lines(&run.stderr) } else { e }
            })?;
            let ok: Vec<String> = report.iter().filter(|r| r.ok).map(|r| r.name.clone()).collect();
            let failed: Vec<String> = report
                .iter()
                .filter(|r| !r.ok)
                .map(|r| format!("{}: {}", r.name, r.error.clone().unwrap_or_else(|| "failed".into())))
                .collect();
            ops::record_install(&p, &ok).map_err(|e| e.to_string())?;
            Config::edit(&p.hub, |c| c.default_targets = targets.clone()).map_err(|e| e.to_string())?;
            for name in &ok {
                for dir in &dirs {
                    ops::link(&p.store(), name, dir).map_err(|e| e.to_string())?;
                }
            }
            if failed.is_empty() { Ok(ok) } else { Err(failed.join(" ")) }
        },
        move |ok| {
            notify(
                match ok.len() {
                    1 => format!("Added {}.", ok[0]),
                    k => format!("Added {k} of {n} skills."),
                },
                Tone::Primary,
            );
            if let Some(first) = ok.first() {
                open_skill(first);
            }
            done();
        },
    );
}

// ── Updates ────────────────────────────────────────────────────────────────────────────────

/// What the last check found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdatesState {
    pub checking: bool,
    pub found: Vec<Update>,
    pub errors: Vec<String>,
    pub checked: bool,
}

fn updates_state() -> Signal<UpdatesState> {
    global::<UpdatesState>()
}

/// The updates found (tracked).
pub fn updates() -> UpdatesState {
    updates_state().get()
}

/// The update waiting for `skill`, if one is.
pub fn update_for(skill: &str) -> Option<Update> {
    updates_state().with(|u| u.found.iter().find(|x| x.skill == skill).cloned())
}

/// Asks GitHub whether each skill's folder changed since it was installed: one request per
/// repository. Set `GITHUB_TOKEN` to raise GitHub's hourly limit.
pub fn check_updates() {
    if updates_state().with_untracked(|u| u.checking) {
        return;
    }
    let Some(s) = snapshot_now() else { return };
    let mut checks = updates::checks(&s);
    updates_state().update(|u| u.checking = true);
    let token = std::env::var("GITHUB_TOKEN").ok();
    let hub = places().hub;
    spawn_app(async move {
        let checks = blocking(move || {
            updates::fill_local(&mut checks);
            checks
        })
        .await
        .unwrap_or_default();
        let mut found = Vec::new();
        let mut errors = Vec::new();
        for check in checks {
            let mut request = HttpRequest::get(check.url())
                .header("Accept", "application/vnd.github+json")
                .header("User-Agent", "SkillHub");
            if let Some(token) = &token {
                request = request.header("Authorization", format!("Bearer {token}"));
            }
            match fetch(request).await {
                Ok(r) if r.ok() => match updates::parse_tree(&check, &r.text()) {
                    Ok(mut checked) => {
                        found.append(&mut checked.updates);
                        errors.append(&mut checked.missing);
                    }
                    Err(e) => errors.push(format!("{}: {e}", check.repo)),
                },
                Ok(r) => errors.push(format!("{}: GitHub answered {}", check.repo, r.status())),
                Err(e) => errors.push(format!("{}: {e}", check.repo)),
            }
        }
        found.sort_by(|a, b| a.skill.cmp(&b.skill));
        let kept = found.clone();
        updates_state().set(UpdatesState {
            checking: false,
            found,
            errors,
            checked: true,
        });
        let _ = blocking(move || {
            Config::edit(&hub, |c| {
                c.last_check = Some(core::now_ms());
                c.found = kept;
            })
        })
        .await;
        reload();
    });
}

/// Updates (or reinstalls) one skill: keeps a copy to undo it, then runs its install command
/// again.
pub fn update(skill: &str) {
    let Some(s) = snapshot_now() else { return };
    let Some(source) = s.skill(skill).and_then(|k| k.repo_source().cloned()) else {
        notify(format!("{skill} has no source to update from."), Tone::Danger);
        return;
    };
    // The version the last check found is the one the CLI installs. With none found, the
    // folder hash is forgotten, and the next check compares the hub's copy.
    let to = updates_state().with_untracked(|u| u.found.iter().find(|x| x.skill == skill).map(|x| x.to.clone()));
    let name = skill.to_owned();
    let name2 = name.clone();
    work(
        format!("update:{skill}"),
        move |p| {
            let _one = one_hub_job();
            let backup = ops::back_up(&p, &name, source.folder_hash.clone()).map_err(|e| e.to_string())?;
            let npx = npx(&p)?;
            let run = install::run(&npx, &install::install_args(&source.package, std::slice::from_ref(&name)), &p.hub)?;
            let report = install::parse_report(&run.stdout)?;
            match report.iter().find(|r| r.name == name) {
                Some(r) if r.ok => {}
                Some(r) => return Err(r.error.clone().unwrap_or_else(|| format!("Updating {name} failed."))),
                None => return Err(format!("The CLI didn't update {name}.")),
            }
            let mut now = core::scan::read_lock(&core::scan::hub_lock(&p.hub))
                .remove(&name)
                .unwrap_or(source);
            now.folder_hash = to;
            ops::note_update(&p, &backup, &name, &now).map_err(|e| e.to_string())?;
            Ok(())
        },
        move |_| {
            updates_state().update(|u| u.found.retain(|x| x.skill != name2));
            notify(format!("Updated {name2}."), Tone::Primary);
        },
    );
}

/// Updates every skill the last check found changed.
pub fn update_all() {
    let names: Vec<String> = updates_state().with_untracked(|u| u.found.iter().map(|x| x.skill.clone()).collect());
    for name in names {
        update(&name);
    }
}

/// Sets a skill's source to a GitHub repository: finds the skill's folder there (`folder`, or
/// the one of its name), records it, and checks for updates again. Gives an error to show, or
/// calls `done`.
pub fn set_source(
    skill: &str,
    repo: &str,
    folder: &str,
    on_error: impl FnOnce(String) + 'static,
    done: impl FnOnce() + 'static,
) {
    let key = format!("source:{skill}");
    if busy(&key) {
        return;
    }
    let (repo, from_url) = match updates::parse_repo(repo) {
        Ok(r) => r,
        Err(e) => return on_error(e),
    };
    let folder = Some(folder.trim().to_owned()).filter(|f| !f.is_empty()).or(from_url);
    set_busy(&key, true);
    let name = skill.to_owned();
    let token = std::env::var("GITHUB_TOKEN").ok();
    spawn_app(async move {
        let mut request = HttpRequest::get(format!("https://api.github.com/repos/{repo}/git/trees/HEAD?recursive=1"))
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "SkillHub");
        if let Some(token) = &token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let found = match fetch(request).await {
            Ok(r) if r.status() == 404 => Err(format!("GitHub has no public repository {repo}.")),
            Ok(r) if r.ok() => updates::find_skill_folder(&r.text(), &name, folder.as_deref()),
            Ok(r) => Err(format!("GitHub answered {}.", r.status())),
            Err(e) => Err(e.to_string()),
        };
        let dir = match found {
            Ok(dir) => dir,
            Err(e) => {
                set_busy(&key, false);
                return on_error(e);
            }
        };
        let source = core::Source {
            package: repo.clone(),
            kind: "github".into(),
            skill_path: Some(if dir.is_empty() { "SKILL.md".into() } else { format!("{dir}/SKILL.md") }),
            commit: None,
            git_ref: None,
            folder_hash: None,
        };
        let (p, n) = (places(), name.clone());
        let saved = blocking(move || {
            let _one = one_hub_job();
            ops::set_source(&p, &n, &source).map_err(|e| e.to_string())
        })
        .await;
        set_busy(&key, false);
        match saved.map_err(|e| e.to_string()).and_then(|r| r) {
            Ok(()) => {
                notify(format!("{name} now comes from {repo}."), Tone::Primary);
                done();
                // The old check's answer for it no longer applies.
                updates_state().update(|u| u.found.retain(|x| x.skill != name));
                reload_then(check_updates);
            }
            Err(e) => on_error(e),
        }
    });
}

/// Marks a skill as the user's own (never checked for updates), or not.
pub fn set_local(skill: &str, local: bool) {
    let name = skill.to_owned();
    work(
        format!("local:{skill}"),
        {
            let name = name.clone();
            move |p| {
                let _one = one_hub_job();
                ops::set_local(&p, &name, local).map_err(|e| e.to_string())
            }
        },
        move |_| {
            if local {
                updates_state().update(|u| u.found.retain(|x| x.skill != name));
                notify(format!("{name} is now local: it won't be checked for updates."), Tone::Primary);
            } else {
                notify(format!("{name} is no longer marked local."), Tone::Primary);
            }
        },
    );
}

/// Turns update checks off for `skills`, or back on; turning them on checks again.
pub fn set_skip_checks(skills: Vec<String>, skip: bool) {
    let key = format!("checks:{}", skills.join(","));
    let names = skills.clone();
    work(
        key,
        move |p| {
            let _one = one_hub_job();
            for name in &skills {
                ops::set_skip_checks(&p, name, skip).map_err(|e| e.to_string())?;
            }
            Ok(())
        },
        move |_| {
            if skip {
                updates_state().update(|u| u.found.retain(|x| !names.contains(&x.skill)));
            } else {
                reload_then(check_updates);
            }
        },
    );
}

/// Puts a skill back as it was before an update.
pub fn undo(entry: &HistoryEntry) {
    let backup = entry.backup.clone();
    let name = entry.skill.clone();
    work(
        format!("undo:{name}"),
        move |p| {
            let _one = one_hub_job();
            ops::undo(&p, &backup).map_err(|e| e.to_string())
        },
        move |_| notify(format!("{name} is back as it was."), Tone::Primary),
    );
}

// ── Removing ───────────────────────────────────────────────────────────────────────────────

/// Asks, then removes every link to a skill and moves its folder to the Trash.
pub fn remove_skill(name: &str) {
    let Some(s) = snapshot_now() else { return };
    let Some(skill) = s.skill(name).cloned() else { return };
    let links = ops::links_of(&s, name);
    let description = match links.len() {
        0 => "Its folder goes to the Trash.".to_owned(),
        1 => "Its folder goes to the Trash, and its one link is removed.".to_owned(),
        n => format!("Its folder goes to the Trash, and its {n} links are removed."),
    };
    let answer = alert_dialog()
        .title(format!("Remove \u{201c}{name}\u{201d} from the hub?"))
        .description(description)
        .cancel("cancel", "Cancel")
        .destructive("remove", "Move to Trash")
        .show();
    let name = name.to_owned();
    spawn_app(async move {
        if !answer.await.is_ok_and(|a| a.action.as_deref() == Some("remove")) {
            return;
        }
        let p = places();
        let store = p.store();
        let unlinked = blocking(move || {
            links.iter().try_for_each(|l| ops::unlink(l, &store)).map_err(|e| e.to_string())
        })
        .await;
        if let Ok(Err(e)) | Err(e) = unlinked.map_err(|e| e.to_string()) {
            notify(e, Tone::Danger);
            reload();
            return;
        }
        match move_to_trash(skill.dir.clone()).await {
            Ok(_) => {
                let (p, n) = (places(), name.clone());
                let forgot = blocking(move || {
                    let _one = one_hub_job();
                    ops::forget(&p, &n).map_err(|e| e.to_string())
                })
                .await;
                if selected_skill().as_deref() == Some(&name) {
                    select_skill(None);
                }
                match forgot.map_err(|e| e.to_string()).and_then(|r| r) {
                    Ok(()) => notify(format!("Moved {name} to the Trash."), Tone::Primary),
                    Err(e) => notify(
                        format!("Moved {name} to the Trash, but its source is still recorded: {e}"),
                        Tone::Warning,
                    ),
                }
            }
            Err(e) => notify(format!("Couldn't move {name} to the Trash: {e}"), Tone::Danger),
        }
        reload();
    });
}

// ── Opening things ─────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
struct Editors(Vec<Editor>);

/// The editors installed here.
pub fn editors() -> Vec<Editor> {
    global::<Editors>().with(|e| e.0.clone())
}

/// The editor "Open in" uses (tracked).
pub fn editor() -> Option<Editor> {
    let chosen = config_state().with(|c| c.0.editor.clone());
    editors::preferred(chosen.as_deref(), &editors())
}

/// Opens `path` in the preferred editor, or in `app`.
pub fn open_in(path: &Path, app: Option<&'static str>) {
    let Some(app) = app.or_else(|| untracked(editor).map(|e| e.app)) else {
        notify("No editor found. Install one, or open the file from Finder.", Tone::Danger);
        return;
    };
    let path = path.to_path_buf();
    if app != untracked(editor).map(|e| e.app).unwrap_or_default() {
        let hub = places().hub;
        spawn_app(async move {
            let _ = blocking(move || Config::edit(&hub, |c| c.editor = Some(app.to_owned()))).await;
            reload();
        });
    }
    spawn_app(async move {
        match blocking(move || editors::open_in(app, &path)).await {
            Ok(Err(e)) => notify(e, Tone::Danger),
            Err(e) => notify(e.to_string(), Tone::Danger),
            Ok(Ok(())) => {}
        }
    });
}

/// Opens a Terminal window in `dir`.
pub fn open_terminal(dir: &Path) {
    let dir = dir.to_path_buf();
    spawn_app(async move {
        let r = blocking(move || {
            std::process::Command::new("open").args(["-a", "Terminal"]).arg(&dir).status()
        })
        .await;
        if !matches!(r, Ok(Ok(s)) if s.success()) {
            notify("Couldn't open Terminal.", Tone::Danger);
        }
    });
}

/// Shows `path` in Finder.
pub fn reveal(path: &Path) {
    let reveal = reveal_path(path.to_path_buf());
    spawn_app(async move {
        if let Err(e) = reveal.await {
            notify(format!("Couldn't show it in Finder: {e}"), Tone::Danger);
        }
    });
}

/// Copies `text`, and says so.
pub fn copy(text: impl Into<String>, what: &str) {
    // The write happens whether or not the answer is awaited.
    drop(set_clipboard(text.into()));
    notify(format!("Copied {what}."), Tone::Primary);
}

/// The updates done, newest first (tracked).
pub fn history() -> Vec<HistoryEntry> {
    config_state().with(|c| c.0.history.clone())
}

/// When updates were last checked (tracked).
pub fn last_check() -> Option<u64> {
    config_state().with(|c| c.0.last_check)
}
