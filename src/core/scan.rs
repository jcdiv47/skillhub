//! Reads the hub and every target from disk into a [`Snapshot`].

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::frontmatter::{parse_frontmatter, validate};
use super::{
    Agent, Config, Entry, EntryState, HubSkill, PROJECT_DIRS, Places, Problem, Severity,
    Snapshot, Source, Target, TargetKind, files,
};

/// The sources a lock file of the `skills` CLI names, by skill name. Reads both the project
/// lock (`skills-lock.json`, version 2) and the global one (`~/.agents/.skill-lock.json`).
pub fn read_lock(path: &Path) -> HashMap<String, Source> {
    let Ok(text) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        log::warn!("{}: not JSON", path.display());
        return HashMap::new();
    };
    let Some(skills) = json.get("skills").and_then(|s| s.as_object()) else {
        return HashMap::new();
    };
    let field = |v: &serde_json::Value, k: &str| v.get(k).and_then(|s| s.as_str()).map(str::to_owned);
    skills
        .iter()
        .filter_map(|(name, v)| {
            let package = field(v, "source")?;
            Some((
                name.clone(),
                Source {
                    package,
                    kind: field(v, "sourceType").unwrap_or_else(|| "github".into()),
                    skill_path: field(v, "skillPath"),
                    commit: field(v, "commit"),
                    git_ref: field(v, "ref"),
                    // The global lock's `skillFolderHash` is GitHub's tree hash for the folder;
                    // a project lock's `computedHash` is the CLI's own hash of the files, which
                    // GitHub doesn't know, so it isn't read.
                    folder_hash: field(v, "skillFolderHash").filter(|h| is_tree_hash(h)),
                },
            ))
        })
        .collect()
}

/// Whether `h` looks like a git object id: 40 hex digits.
fn is_tree_hash(h: &str) -> bool {
    h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The hub's lock file, written by the CLI.
pub fn hub_lock(hub: &Path) -> PathBuf {
    hub.join("skills-lock.json")
}

/// Reads everything the app shows.
pub fn scan(places: &Places) -> Snapshot {
    let config = Config::load(&places.hub);
    let store = places.store();
    let store_real = fs::canonicalize(&store).ok();
    let lock = read_lock(&hub_lock(&places.hub));
    let global_lock = read_lock(&places.home.join(".agents/.skill-lock.json"));

    let mut skills = read_store(&store, &lock, &global_lock, &config);
    skills.sort_by(|a, b| {
        // Packages by name, then local skills, then the ones of no known source.
        (a.origin(), &a.name).cmp(&(b.origin(), &b.name))
    });

    let mut targets: Vec<Target> = Agent::ALL
        .iter()
        .map(|&agent| {
            let dir = places.home.join(agent.global_dir());
            let mut t = Target {
                id: format!("global:{}", agent.id()),
                kind: TargetKind::Global(agent),
                dirs: vec![dir.clone()],
                link_dir: dir.clone(),
                entries: Vec::new(),
            };
            t.entries = read_dir(&dir, agent.global_dir(), store_real.as_deref(), &global_lock);
            t
        })
        .collect();

    for root in &config.projects {
        let lock = read_lock(&root.join("skills-lock.json"));
        let dirs: Vec<PathBuf> = PROJECT_DIRS.iter().map(|d| root.join(d)).collect();
        let link_dir = PROJECT_DIRS
            .iter()
            .map(|d| root.join(d))
            .find(|d| d.is_dir())
            .unwrap_or_else(|| root.join(PROJECT_DIRS[0]));
        let mut entries = Vec::new();
        for rel in PROJECT_DIRS {
            entries.extend(read_dir(&root.join(rel), rel, store_real.as_deref(), &lock));
        }
        entries.sort_by(|a, b| (&a.name, &a.folder).cmp(&(&b.name, &b.folder)));
        targets.push(Target {
            id: project_id(root),
            kind: TargetKind::Project { root: root.clone() },
            dirs,
            link_dir,
            entries,
        });
    }

    Snapshot {
        hub: places.hub.clone(),
        store,
        skills,
        targets,
    }
}

/// The target id of a project.
pub fn project_id(root: &Path) -> String {
    format!("project:{}", root.display())
}

fn read_store(
    store: &Path,
    lock: &HashMap<String, Source>,
    global_lock: &HashMap<String, Source>,
    config: &Config,
) -> Vec<HubSkill> {
    let Ok(dir) = fs::read_dir(store) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in dir.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !path.is_dir() {
            continue;
        }
        let record = config.skills.get(&name);
        let recorded = record.and_then(|r| r.source.as_ref()).map(Source::from);
        // A skill with no source of its own takes the global lock's entry of its name: it was
        // installed globally from there before it came into the hub.
        let source = lock
            .get(&name)
            .cloned()
            .or_else(|| recorded.clone())
            .or_else(|| global_lock.get(&name).cloned())
            .map(|mut s| {
            // The hub's lock has no folder hash: take the one the app recorded at its last
            // update, else the global lock's, where an adopted skill came from.
            if s.folder_hash.is_none() {
                let same = |o: &&Source| o.package == s.package && o.skill_path == s.skill_path;
                s.folder_hash = recorded
                    .as_ref()
                    .filter(same)
                    .and_then(|o| o.folder_hash.clone())
                    .or_else(|| global_lock.get(&name).filter(same).and_then(|o| o.folder_hash.clone()));
            }
            s
        });
        let (description, problems) = match fs::read_to_string(path.join("SKILL.md")) {
            Ok(doc) => {
                let f = parse_frontmatter(&doc);
                let problems = validate(&name, &f);
                (f.description, problems)
            }
            Err(_) => (
                String::new(),
                vec![Problem {
                    severity: Severity::Error,
                    message: "The folder has no SKILL.md.".into(),
                }],
            ),
        };
        let (files, bytes) = files::count(&path);
        let installed_at = record.and_then(|r| r.installed_at).or_else(|| {
            fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
        });
        out.push(HubSkill {
            name,
            dir: path,
            description,
            source,
            local: record.is_some_and(|r| r.local),
            skip_checks: record.is_some_and(|r| r.skip_checks),
            installed_at,
            files,
            bytes,
            problems,
        });
    }
    out
}

/// The entries of one skills folder.
fn read_dir(
    dir: &Path,
    folder: &str,
    store_real: Option<&Path>,
    lock: &HashMap<String, Source>,
) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let is_link = fs::symlink_metadata(&path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let state = match fs::canonicalize(&path) {
            Err(_) if is_link => EntryState::Broken {
                target: fs::read_link(&path).unwrap_or_default(),
            },
            Err(_) => continue,
            Ok(real) => {
                let in_store = store_real
                    .is_some_and(|s| real.parent() == Some(s) && real.is_dir());
                if in_store {
                    EntryState::Linked {
                        skill: real
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    }
                } else if real.join("SKILL.md").is_file() {
                    EntryState::Unmanaged {
                        source: lock.get(&name).cloned(),
                        real,
                        is_link,
                    }
                } else {
                    continue;
                }
            }
        };
        out.push(Entry {
            name,
            path,
            folder: folder.to_owned(),
            state,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}
