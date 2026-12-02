//! Whether a skill has a new version upstream, checked the way the `skills` CLI checks global
//! skills: GitHub's id for the skill's folder (its git tree hash) now, against the one it was
//! installed at. Any change to a file in the folder changes the id; changes elsewhere in the
//! repository don't. One request per repository, however many skills it gave.
//!
//! A skill whose id wasn't recorded (installed into the hub before the app kept them) is
//! compared by the id of its folder in the hub, computed as Git would.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use super::{HubSkill, Origin, Snapshot};

/// A skill with a new version upstream.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub skill: String,
    pub repo: String,
    /// The folder hash it has, when known.
    #[serde(default)]
    pub from: Option<String>,
    /// The folder hash upstream.
    pub to: String,
}

/// The updates found last time that still apply: the skill is still in the hub, still checked,
/// and hasn't reached the version found.
pub fn still_pending(found: Vec<Update>, snapshot: &Snapshot) -> Vec<Update> {
    found
        .into_iter()
        .filter(|u| {
            snapshot.skill(&u.skill).is_some_and(|k| {
                is_checkable(k)
                    && k.source.as_ref().and_then(|s| s.folder_hash.as_deref()) != Some(u.to.as_str())
            })
        })
        .collect()
}

/// A skill to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    /// Its folder in the repository; empty at the root.
    pub dir: String,
    /// Its folder hash: the one recorded, or, once [`fill_local`] ran, the hub copy's.
    pub hash: Option<String>,
    /// Its folder in the hub.
    pub path: PathBuf,
}

/// One request: a repository at a branch (none: its default), and the skills installed from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub repo: String,
    pub git_ref: Option<String>,
    pub skills: Vec<Item>,
}

impl Check {
    pub fn url(&self) -> String {
        let git_ref = self.git_ref.as_deref().unwrap_or("HEAD").replace('/', "%2F");
        format!(
            "https://api.github.com/repos/{}/git/trees/{git_ref}?recursive=1",
            self.repo
        )
    }
}

/// The requests that check every skill installed from GitHub.
pub fn checks(snapshot: &Snapshot) -> Vec<Check> {
    let mut out: Vec<Check> = Vec::new();
    for skill in &snapshot.skills {
        let Some((repo, git_ref, item)) = checkable(skill) else {
            continue;
        };
        match out.iter_mut().find(|c| c.repo == repo && c.git_ref == git_ref) {
            Some(c) => c.skills.push(item),
            None => out.push(Check {
                repo,
                git_ref,
                skills: vec![item],
            }),
        }
    }
    out
}

/// Whether a skill is checked: it came from GitHub, the lock says where in the repo, and the
/// user hasn't turned its checks off.
pub fn is_checkable(skill: &HubSkill) -> bool {
    checkable(skill).is_some()
}

/// Why a skill isn't checked for updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unchecked {
    /// Nothing records where it came from: the user should say.
    NoSource,
    /// Its source isn't a GitHub folder the app can check.
    NotGitHub,
    /// The user turned its checks off.
    Off,
    /// The user's own skill, with no upstream.
    Local,
}

/// Why `skill` isn't checked; none when it is.
pub fn unchecked(skill: &HubSkill) -> Option<Unchecked> {
    match skill.origin() {
        Origin::Local => Some(Unchecked::Local),
        Origin::Unknown => Some(Unchecked::NoSource),
        Origin::Repo(_) if skill.skip_checks => Some(Unchecked::Off),
        Origin::Repo(_) if !is_checkable(skill) => Some(Unchecked::NotGitHub),
        Origin::Repo(_) => None,
    }
}

/// Whether `skill` comes from a GitHub folder the app can check, whether or not its checks
/// are on: what turning them off or on applies to.
pub fn can_check(skill: &HubSkill) -> bool {
    eligible(skill).is_some()
}

fn checkable(skill: &HubSkill) -> Option<(String, Option<String>, Item)> {
    if skill.skip_checks {
        return None;
    }
    eligible(skill)
}

fn eligible(skill: &HubSkill) -> Option<(String, Option<String>, Item)> {
    let source = skill.repo_source()?;
    let item = Item {
        name: skill.name.clone(),
        dir: source.skill_dir()?,
        hash: source.folder_hash.clone(),
        path: skill.dir.clone(),
    };
    Some((source.github_repo()?, source.git_ref.clone(), item))
}

/// Gives each skill with no recorded folder hash its hub copy's. Reads the disk: call it off
/// the UI thread.
pub fn fill_local(checks: &mut [Check]) {
    for item in checks.iter_mut().flat_map(|c| &mut c.skills) {
        if item.hash.is_none() {
            item.hash = tree_hash(&item.path).ok().flatten();
        }
    }
}

/// What one request found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub updates: Vec<Update>,
    /// Skills whose folder the repository no longer has, as messages.
    pub missing: Vec<String>,
}

/// Reads GitHub's tree of the repository into the check's updates.
pub fn parse_tree(check: &Check, body: &str) -> Result<Checked, String> {
    let json: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("GitHub answered something else: {e}"))?;
    if let Some(message) = json.get("message").and_then(|m| m.as_str()) {
        return Err(format!("GitHub: {message}"));
    }
    let root = json
        .get("sha")
        .and_then(|s| s.as_str())
        .ok_or("GitHub sent no tree.")?;
    let entries = json.get("tree").and_then(|t| t.as_array()).cloned().unwrap_or_default();
    let truncated = json.get("truncated").and_then(|t| t.as_bool()).unwrap_or(false);
    let folder = |dir: &str| -> Option<String> {
        if dir.is_empty() {
            return Some(root.to_owned());
        }
        entries.iter().find_map(|e| {
            (e.get("type")?.as_str()? == "tree" && e.get("path")?.as_str()? == dir)
                .then(|| e.get("sha")?.as_str().map(str::to_owned))?
        })
    };
    let mut out = Checked::default();
    for item in &check.skills {
        match folder(&item.dir) {
            Some(now) if item.hash.as_deref() != Some(now.as_str()) => out.updates.push(Update {
                skill: item.name.clone(),
                repo: check.repo.clone(),
                from: item.hash.clone(),
                to: now,
            }),
            Some(_) => {}
            None if truncated => out.missing.push(format!(
                "{}: {} is too large for GitHub to list.",
                item.name, check.repo
            )),
            None => out.missing.push(format!(
                "{}: {} no longer has {}.",
                item.name,
                check.repo,
                if item.dir.is_empty() { "it" } else { &item.dir }
            )),
        }
    }
    Ok(out)
}

/// A folder's git tree hash, as Git computes it for a commit holding the folder; none for a
/// folder with no files (Git doesn't keep empty folders).
pub fn tree_hash(dir: &Path) -> io::Result<Option<String>> {
    Ok(tree_id(dir)?.map(|id| hex(&id)))
}

fn tree_id(dir: &Path) -> io::Result<Option<[u8; 20]>> {
    // (name as Git sorts it, mode, name, id)
    let mut entries: Vec<(Vec<u8>, &str, String, [u8; 20])> = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Never in a repository: Git's own folder, and the Finder's.
        if name == ".git" || name == ".DS_Store" {
            continue;
        }
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)?;
        let (mode, id) = if meta.file_type().is_symlink() {
            let target = std::fs::read_link(&path)?;
            ("120000", object("blob", target.to_string_lossy().as_bytes()))
        } else if meta.is_dir() {
            match tree_id(&path)? {
                Some(id) => ("40000", id),
                None => continue,
            }
        } else {
            ("100644", object("blob", &std::fs::read(&path)?))
        };
        let mode = if mode == "100644" && is_executable(&meta) { "100755" } else { mode };
        let mut key = name.as_bytes().to_vec();
        if mode == "40000" {
            key.push(b'/');
        }
        entries.push((key, mode, name, id));
    }
    if entries.is_empty() {
        return Ok(None);
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut body = Vec::new();
    for (_, mode, name, id) in &entries {
        body.extend_from_slice(format!("{mode} {name}\0").as_bytes());
        body.extend_from_slice(id);
    }
    Ok(Some(object("tree", &body)))
}

#[cfg(unix)]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    false
}

/// A git object's id.
fn object(kind: &str, body: &[u8]) -> [u8; 20] {
    let mut h = Sha1::new();
    h.update(format!("{kind} {}\0", body.len()).as_bytes());
    h.update(body);
    h.finalize().into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What the user gave as a skill's source: `owner/repo`, or a GitHub URL, which may name the
/// skill's folder (`…/tree/<branch>/<folder>`). Gives the repository and that folder.
pub fn parse_repo(input: &str) -> Result<(String, Option<String>), String> {
    let input = input.trim();
    let rest = input
        .strip_prefix("https://github.com/")
        .or_else(|| input.strip_prefix("http://github.com/"))
        .or_else(|| input.strip_prefix("github.com/"))
        .unwrap_or(input);
    let rest = rest.trim_end_matches('/');
    let mut parts = rest.split('/');
    let (Some(owner), Some(repo)) = (parts.next(), parts.next()) else {
        return Err("Give the repository as owner/repo or its GitHub URL.".into());
    };
    let repo = repo.trim_end_matches(".git");
    let ok = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if !ok(owner) || !ok(repo) {
        return Err("Give the repository as owner/repo or its GitHub URL.".into());
    }
    // `tree/<branch>/<folder>` or `blob/<branch>/<folder>/SKILL.md`.
    let folder = match parts.next() {
        Some("tree" | "blob") => {
            parts.next();
            let path: Vec<&str> = parts.collect();
            let path = path.join("/");
            let path = path.strip_suffix("/SKILL.md").or(path.strip_suffix("SKILL.md")).unwrap_or(&path);
            Some(path.trim_end_matches('/').to_owned()).filter(|p| !p.is_empty())
        }
        _ => None,
    };
    Ok((format!("{owner}/{repo}"), folder))
}

/// Finds a skill's folder in GitHub's tree of a repository: `folder` when given (it must hold a
/// SKILL.md), else the one folder named `name` that does, else the root's SKILL.md.
pub fn find_skill_folder(body: &str, name: &str, folder: Option<&str>) -> Result<String, String> {
    let json: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("GitHub answered something else: {e}"))?;
    if let Some(message) = json.get("message").and_then(|m| m.as_str()) {
        return Err(format!("GitHub: {message}"));
    }
    let skill_mds: Vec<&str> = json
        .get("tree")
        .and_then(|t| t.as_array())
        .map(|t| {
            t.iter()
                .filter(|e| e.get("type").and_then(|t| t.as_str()) == Some("blob"))
                .filter_map(|e| e.get("path")?.as_str())
                .filter(|p| *p == "SKILL.md" || p.ends_with("/SKILL.md"))
                .collect()
        })
        .unwrap_or_default();
    let dir_of = |p: &str| p.strip_suffix("SKILL.md").unwrap_or(p).trim_end_matches('/').to_owned();
    if let Some(folder) = folder.map(|f| f.trim().trim_matches('/')) {
        let want = if folder.is_empty() { "SKILL.md".to_owned() } else { format!("{folder}/SKILL.md") };
        return skill_mds
            .iter()
            .find(|p| **p == want)
            .map(|p| dir_of(p))
            .ok_or_else(|| format!("The repository has no SKILL.md in {}.", if folder.is_empty() { "its root" } else { folder }));
    }
    let named: Vec<&str> = skill_mds
        .iter()
        .copied()
        .filter(|p| dir_of(p).rsplit('/').next() == Some(name))
        .collect();
    match named.as_slice() {
        [one] => Ok(dir_of(one)),
        [] if skill_mds.contains(&"SKILL.md") => Ok(String::new()),
        [] => Err(format!("The repository has no folder named {name} with a SKILL.md. Give its folder.")),
        _ => Err(format!(
            "The repository has {} folders named {name}. Give the one to use: {}.",
            named.len(),
            named.iter().map(|p| dir_of(p)).collect::<Vec<_>>().join(", ")
        )),
    }
}
