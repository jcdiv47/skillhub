//! The changes the app makes on disk: links in and out, adopting a skill into the hub, and the
//! copies kept to undo an update.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::config::{Config, HISTORY, HistoryEntry, Record, RecordSource};
use super::scan::hub_lock;
use super::{Entry, EntryState, Places, Snapshot, Source, now_ms};

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

#[cfg(unix)]
fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
}

fn remove_link(p: &Path) -> io::Result<()> {
    #[cfg(windows)]
    if fs::remove_dir(p).is_ok() {
        return Ok(());
    }
    fs::remove_file(p)
}

/// Whether `path` resolves into the hub's skills folder.
fn leads_into(path: &Path, store: &Path) -> bool {
    match (fs::canonicalize(path), fs::canonicalize(store)) {
        (Ok(real), Ok(store)) => real.parent() == Some(store.as_path()),
        _ => false,
    }
}

/// Links the hub skill `skill` into `dir`, making the folder when needed. A link there already
/// leading to it is kept; a broken one is replaced. Anything else of that name is left alone.
pub fn link(store: &Path, skill: &str, dir: &Path) -> io::Result<PathBuf> {
    let target = store.join(skill);
    if !target.is_dir() {
        return Err(err(format!("The hub has no skill named {skill}.")));
    }
    let dest = dir.join(skill);
    if exists(&dest) {
        if is_link(&dest) && leads_into(&dest, store) && fs::canonicalize(&dest)? == fs::canonicalize(&target)? {
            return Ok(dest);
        }
        if is_link(&dest) && fs::canonicalize(&dest).is_err() {
            remove_link(&dest)?;
        } else {
            return Err(err(format!(
                "{} already has a {skill} that isn't the hub's. Adopt it or remove it first.",
                dir.display()
            )));
        }
    }
    fs::create_dir_all(dir)?;
    symlink(&target, &dest)?;
    Ok(dest)
}

/// Removes a link the hub made (or a broken one). A folder, or a link leading anywhere but the
/// hub, is refused: unlinking never deletes a skill.
pub fn unlink(path: &Path, store: &Path) -> io::Result<()> {
    if !is_link(path) {
        return Err(err(format!("{} is a folder, not a link.", path.display())));
    }
    if fs::canonicalize(path).is_ok() && !leads_into(path, store) {
        return Err(err(format!("{} doesn't lead into the hub.", path.display())));
    }
    remove_link(path)
}

/// Points a broken link at the hub's skill of the same name.
pub fn repair(entry: &Entry, store: &Path) -> io::Result<()> {
    if !matches!(entry.state, EntryState::Broken { .. }) {
        return Err(err(format!("{} isn't broken.", entry.path.display())));
    }
    let target = store.join(&entry.name);
    if !target.is_dir() {
        return Err(err(format!(
            "The hub has no skill named {}: add it, or remove the link.",
            entry.name
        )));
    }
    remove_link(&entry.path)?;
    symlink(&target, &entry.path)
}

/// Moves a skill the hub doesn't manage into it, leaving a link where it was, and remembers its
/// source when a lock file named one.
pub fn adopt(places: &Places, entry: &Entry) -> io::Result<PathBuf> {
    let EntryState::Unmanaged { real, source, .. } = &entry.state else {
        return Err(err(format!("{} is already the hub's.", entry.name)));
    };
    let store = places.store();
    let dest = store.join(&entry.name);
    if exists(&dest) {
        return Err(err(format!(
            "The hub already has a skill named {}. Remove this copy, or rename one.",
            entry.name
        )));
    }
    fs::create_dir_all(&store)?;
    move_dir(real, &dest)?;
    symlink(&dest, real)?;
    Config::edit(&places.hub, |c| {
        let record = c.skills.entry(entry.name.clone()).or_default();
        record.installed_at = Some(now_ms());
        if let Some(source) = source {
            record.source = Some(RecordSource::from(source));
        }
    })?;
    Ok(dest)
}

/// Moves a folder, copying it when a rename can't (another volume).
fn move_dir(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_dir(from, to)?;
    fs::remove_dir_all(from)
}

/// Copies a folder and what it holds; links inside are copied as what they lead to.
pub fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &dest)?;
        } else {
            fs::copy(&path, &dest)?;
        }
    }
    Ok(())
}

/// The links into the hub skill `skill`, across every target.
pub fn links_of(snapshot: &Snapshot, skill: &str) -> Vec<PathBuf> {
    snapshot
        .targets
        .iter()
        .flat_map(|t| &t.entries)
        .filter(|e| matches!(&e.state, EntryState::Linked { skill: s } if s == skill))
        .map(|e| e.path.clone())
        .collect()
}

/// A skill's entry in the hub's lock file, as the CLI wrote it.
fn lock_entry(hub: &Path, skill: &str) -> Option<serde_json::Value> {
    let text = fs::read_to_string(hub_lock(hub)).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    json.get("skills")?.get(skill).cloned()
}

/// Sets a skill's entry in the hub's lock file, or removes it, keeping the rest as it was.
fn set_lock_entry(hub: &Path, skill: &str, entry: Option<serde_json::Value>) -> io::Result<()> {
    let path = hub_lock(hub);
    let mut json: serde_json::Value = match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| err(format!("{}: {e}", path.display())))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound && entry.is_none() => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => serde_json::json!({ "version": 2, "skills": {} }),
        Err(e) => return Err(e),
    };
    let skills = json
        .as_object_mut()
        .ok_or_else(|| err(format!("{}: not a lock file", path.display())))?
        .entry("skills")
        .or_insert_with(|| serde_json::json!({}));
    let Some(skills) = skills.as_object_mut() else {
        return Err(err(format!("{}: not a lock file", path.display())));
    };
    match entry {
        Some(e) => {
            skills.insert(skill.to_owned(), e);
        }
        None => {
            skills.remove(skill);
        }
    }
    let mut text = serde_json::to_string_pretty(&json).map_err(|e| err(e.to_string()))?;
    text.push('\n');
    fs::write(&path, text)
}

/// Forgets a skill that left the hub: its record and its lock entry, so a later skill of the
/// same name doesn't take its source.
pub fn forget(places: &Places, skill: &str) -> io::Result<()> {
    set_lock_entry(&places.hub, skill, None)?;
    Config::edit(&places.hub, |c| {
        c.skills.remove(skill);
    })
}

/// Sets where a skill comes from, as the user gave it. Its entry in the hub's lock is dropped
/// when it names another package or folder, so the source given is the one used; an update
/// through the CLI writes a new one. An update the last check found for it no longer applies.
pub fn set_source(places: &Places, skill: &str, source: &Source) -> io::Result<()> {
    let locked = lock_entry(&places.hub, skill).map(|e| {
        let field = |k: &str| e.get(k).and_then(|s| s.as_str()).map(str::to_owned);
        (field("source"), field("skillPath"))
    });
    if locked.is_some_and(|(package, path)| {
        package.as_deref() != Some(source.package.as_str()) || path != source.skill_path
    }) {
        set_lock_entry(&places.hub, skill, None)?;
    }
    Config::edit(&places.hub, |c| {
        let record = c.skills.entry(skill.to_owned()).or_default();
        record.source = Some(RecordSource::from(source));
        // A source given says it isn't the user's own.
        record.local = false;
        c.found.retain(|u| u.skill != skill);
    })
}

/// Marks a skill as the user's own, or not. A local skill is never checked for updates.
pub fn set_local(places: &Places, skill: &str, local: bool) -> io::Result<()> {
    Config::edit(&places.hub, |c| {
        c.skills.entry(skill.to_owned()).or_default().local = local;
        if local {
            c.found.retain(|u| u.skill != skill);
        }
    })
}

/// Turns a skill's update checks off, or back on. With them off, an update found for it no
/// longer applies.
pub fn set_skip_checks(places: &Places, skill: &str, skip: bool) -> io::Result<()> {
    Config::edit(&places.hub, |c| {
        c.skills.entry(skill.to_owned()).or_default().skip_checks = skip;
        if skip {
            c.found.retain(|u| u.skill != skill);
        }
    })
}

/// Remembers a skill just installed.
pub fn record_install(places: &Places, names: &[String]) -> io::Result<()> {
    let now = now_ms();
    Config::edit(&places.hub, |c| {
        for name in names {
            c.skills
                .entry(name.clone())
                .or_insert_with(Record::default)
                .installed_at = Some(now);
        }
    })
}

/// Keeps a copy of a skill before an update replaces it.
pub fn back_up(places: &Places, skill: &str, from: Option<String>) -> io::Result<PathBuf> {
    let backup = places
        .hub
        .join(".history")
        .join(format!("{skill}-{}", now_ms()));
    copy_dir(&places.store().join(skill), &backup)?;
    let entry = HistoryEntry {
        skill: skill.to_owned(),
        from,
        to: None,
        at: now_ms(),
        backup: backup.clone(),
        lock: lock_entry(&places.hub, skill),
    };
    let dropped = Config::edit(&places.hub, |c| {
        c.history.insert(0, entry);
        c.history.split_off(c.history.len().min(HISTORY))
    })?;
    for old in dropped {
        let _ = fs::remove_dir_all(old.backup);
    }
    Ok(backup)
}

/// Notes the version an update reached: on its history entry, and as the skill's source, so
/// the next check compares with its folder hash.
pub fn note_update(places: &Places, backup: &Path, skill: &str, source: &Source) -> io::Result<()> {
    Config::edit(&places.hub, |c| {
        if let Some(h) = c.history.iter_mut().find(|h| h.backup == backup) {
            h.to = source.folder_hash.clone();
        }
        c.skills.entry(skill.to_owned()).or_default().source = Some(RecordSource::from(source));
    })
}

/// Puts a skill back as it was before an update, its lock entry and folder hash too, so they
/// name the version the folder holds and the update is offered again.
pub fn undo(places: &Places, backup: &Path) -> io::Result<()> {
    let config = Config::load(&places.hub);
    let Some(entry) = config.history.iter().find(|h| h.backup == backup) else {
        return Err(err("That update can't be undone any more."));
    };
    let dir = places.store().join(&entry.skill);
    let staged = places.hub.join(".history").join(format!("{}-undo", entry.skill));
    let _ = fs::remove_dir_all(&staged);
    copy_dir(backup, &staged)?;
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::rename(&staged, &dir)?;
    set_lock_entry(&places.hub, &entry.skill, entry.lock.clone())?;
    let (skill, from) = (entry.skill.clone(), entry.from.clone());
    Config::edit(&places.hub, |c| {
        c.history.retain(|h| h.backup != backup);
        if let Some(source) = c.skills.get_mut(&skill).and_then(|r| r.source.as_mut()) {
            source.folder_hash = from;
        }
    })?;
    let _ = fs::remove_dir_all(backup);
    Ok(())
}
