//! What the hub remembers beside its skills: `<hub>/skillhub.json`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use super::Source;

/// The hub's settings and records.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    /// The project folders the app shows, in the order they were added.
    pub projects: Vec<PathBuf>,
    /// The editor "Open in" uses, by its app name.
    pub editor: Option<String>,
    /// The targets new skills are linked into, by target id: the last choice.
    pub default_targets: Vec<String>,
    /// What the hub knows of each skill beyond the CLI's lock file, by name.
    pub skills: BTreeMap<String, Record>,
    /// When updates were last checked, in milliseconds since 1970.
    pub last_check: Option<u64>,
    /// Updates done, newest first, for undoing them.
    pub history: Vec<HistoryEntry>,
    /// What the last check found, shown until the next one.
    pub found: Vec<super::updates::Update>,
}

/// What the hub knows of one skill.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Record {
    pub installed_at: Option<u64>,
    /// The source of an adopted skill, found in the lock file beside it.
    pub source: Option<RecordSource>,
    /// The user's own skill: it has no upstream, so it is never checked for updates.
    #[serde(skip_serializing_if = "is_false")]
    pub local: bool,
    /// Updates aren't checked for it: it keeps the version it has until updated by hand.
    #[serde(skip_serializing_if = "is_false")]
    pub skip_checks: bool,
}

fn is_false(b: &bool) -> bool {
    !b
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RecordSource {
    pub package: String,
    pub kind: String,
    pub skill_path: Option<String>,
    pub commit: Option<String>,
    pub git_ref: Option<String>,
    pub folder_hash: Option<String>,
}

impl From<&Source> for RecordSource {
    fn from(s: &Source) -> Self {
        Self {
            package: s.package.clone(),
            kind: s.kind.clone(),
            skill_path: s.skill_path.clone(),
            commit: s.commit.clone(),
            git_ref: s.git_ref.clone(),
            folder_hash: s.folder_hash.clone(),
        }
    }
}

impl From<&RecordSource> for Source {
    fn from(s: &RecordSource) -> Self {
        Self {
            package: s.package.clone(),
            kind: s.kind.clone(),
            skill_path: s.skill_path.clone(),
            commit: s.commit.clone(),
            git_ref: s.git_ref.clone(),
            folder_hash: s.folder_hash.clone(),
        }
    }
}

/// An update done: the copy kept from before it, to undo it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HistoryEntry {
    pub skill: String,
    /// The skill's folder hash before the update and after it, when known.
    pub from: Option<String>,
    pub to: Option<String>,
    pub at: u64,
    /// The skill's folder as it was, kept under `<hub>/.history`.
    pub backup: PathBuf,
    /// The skill's entry in the hub's lock file as it was; none if it had no entry. Undoing
    /// puts it back, so the lock names the commit the folder holds again.
    pub lock: Option<serde_json::Value>,
}

/// How many updates are kept for undoing.
pub const HISTORY: usize = 30;

impl Config {
    fn path(hub: &Path) -> PathBuf {
        hub.join("skillhub.json")
    }

    /// The hub's config; the defaults when it has none, or it cannot be read.
    pub fn load(hub: &Path) -> Self {
        Self::read(hub).unwrap_or_else(|e| {
            log::warn!("skillhub.json: {e}");
            Self::default()
        })
    }

    /// The hub's config; the defaults when it has none, an error when it can't be read.
    fn read(hub: &Path) -> io::Result<Self> {
        match std::fs::read_to_string(Self::path(hub)) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| {
                io::Error::other(format!("{}: {e}", Self::path(hub).display()))
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, hub: &Path) -> io::Result<()> {
        std::fs::create_dir_all(hub)?;
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let path = Self::path(hub);
        // A temporary file of its own, so two saves never write into one.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let tmp = path.with_extension(format!(
            "json.{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&tmp, text + "\n")?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// Changes the config on disk: loads it, applies `f`, saves it. One edit at a time, so two
    /// at once each keep the other's change; a file that can't be read is left alone rather
    /// than replaced by the defaults.
    pub fn edit<T>(hub: &Path, f: impl FnOnce(&mut Config) -> T) -> io::Result<T> {
        static EDITING: Mutex<()> = Mutex::new(());
        let _one = EDITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut config = Self::read(hub)?;
        let out = f(&mut config);
        config.save(hub)?;
        Ok(out)
    }
}
