//! The hub, with no UI: where its skills live, where they are linked, what installed them, and
//! the changes on disk the app makes. Nothing here knows NSH, so `cargo test` covers it as plain
//! Rust.
//!
//! The hub is one folder (by default `~/.skillhub`). The `skills` CLI
//! installs into it as into a project: each skill is `<hub>/.agents/skills/<name>`, and its
//! source and commit go to `<hub>/skills-lock.json`. The app links those folders into the
//! folders agents read ([`Target`]s): the global ones in the home folder, and each project's.

pub mod config;
pub mod editors;
pub mod files;
pub mod frontmatter;
pub mod install;
pub mod ops;
pub mod paths;
pub mod scan;
pub mod updates;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

pub use config::Config;
pub use scan::scan;

/// How bad a [`Problem`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warning,
    Error,
}

/// Something wrong with a skill's SKILL.md.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub severity: Severity,
    pub message: String,
}

/// Where a skill came from: what `npx skills add` was given, and the version it installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// What `npx skills add` takes: `owner/repo`, a URL, or a folder.
    pub package: String,
    /// `github`, `git`, `local`, …, as the CLI's lock file says.
    pub kind: String,
    /// The skill's SKILL.md inside the package, as `skills/engineering/tdd/SKILL.md`.
    pub skill_path: Option<String>,
    /// The commit it was installed from, when the CLI recorded one.
    pub commit: Option<String>,
    /// The branch or tag it follows, when it was installed from one; otherwise the default.
    pub git_ref: Option<String>,
    /// GitHub's id for the skill's folder (its git tree hash) at the version installed: what an
    /// update check compares with the folder's id now.
    pub folder_hash: Option<String>,
}

impl Source {
    /// The GitHub repository, `owner/repo`, when the package is one.
    pub fn github_repo(&self) -> Option<String> {
        if self.kind != "github" {
            return None;
        }
        let p = self.package.trim_end_matches(".git").trim_end_matches('/');
        let p = p
            .strip_prefix("https://github.com/")
            .or_else(|| p.strip_prefix("http://github.com/"))
            .or_else(|| p.strip_prefix("github.com/"))
            .unwrap_or(p);
        let mut parts = p.split('/');
        match (parts.next(), parts.next()) {
            (Some(o), Some(r)) if !o.is_empty() && !r.is_empty() => Some(format!("{o}/{r}")),
            _ => None,
        }
    }

    /// The folder of the skill inside its repository, as `skills/engineering/tdd`; empty at the
    /// root.
    pub fn skill_dir(&self) -> Option<String> {
        let path = self.skill_path.as_deref()?;
        Some(match path.rsplit_once('/') {
            Some((dir, _)) => dir.to_owned(),
            None => String::new(),
        })
    }

    /// The command that installs (and updates) the skill `name` from this source.
    pub fn command(&self, name: &str) -> String {
        format!("npx skills add {} --skill {name}", self.package)
    }

    /// The commit, shortened as Git shows it.
    pub fn short_commit(&self) -> Option<&str> {
        self.commit.as_deref().map(short)
    }
}

/// A commit, shortened as Git shows it.
pub fn short(commit: &str) -> &str {
    &commit[..commit.len().min(7)]
}

/// A skill in the hub.
#[derive(Clone, Debug, PartialEq)]
pub struct HubSkill {
    /// Its folder's name, which is how agents and links name it.
    pub name: String,
    /// Its folder in the hub.
    pub dir: PathBuf,
    pub description: String,
    pub source: Option<Source>,
    /// The user marked it as their own: it has no upstream.
    pub local: bool,
    /// The user turned off update checks for it.
    pub skip_checks: bool,
    /// When it was installed or adopted, in milliseconds since 1970.
    pub installed_at: Option<u64>,
    /// How many files it has, and their size in bytes.
    pub files: usize,
    pub bytes: u64,
    pub problems: Vec<Problem>,
}

/// Where a skill came from, as far as the hub knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin<'a> {
    /// A package it can be installed from again: `owner/repo`, or a URL.
    Repo(&'a str),
    /// The user's own: marked so, or installed from a folder on this Mac.
    Local,
    /// Nothing records where it came from.
    Unknown,
}

impl HubSkill {
    pub fn origin(&self) -> Origin<'_> {
        match &self.source {
            _ if self.local => Origin::Local,
            Some(s) if s.kind == "local" => Origin::Local,
            Some(s) => Origin::Repo(&s.package),
            None => Origin::Unknown,
        }
    }

    /// The package it came from, when it came from one: the group the list shows it under.
    pub fn group(&self) -> Option<&str> {
        match self.origin() {
            Origin::Repo(package) => Some(package),
            _ => None,
        }
    }

    /// Its source, when it has one it can be installed from again.
    pub fn repo_source(&self) -> Option<&Source> {
        self.group().and(self.source.as_ref())
    }
}

/// The agents whose global skills folders the hub links into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Agent {
    Claude,
    Agents,
    Codex,
    Pi,
}

impl Agent {
    pub const ALL: [Agent; 4] = [Agent::Claude, Agent::Agents, Agent::Codex, Agent::Pi];

    /// The name the app shows.
    pub fn label(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Agents => "Agents",
            Agent::Codex => "Codex",
            Agent::Pi => "Pi",
        }
    }

    /// The short name the matrix's columns use.
    pub fn short_label(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            other => other.label(),
        }
    }

    /// A stable id, for settings and keys.
    pub fn id(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Agents => "agents",
            Agent::Codex => "codex",
            Agent::Pi => "pi",
        }
    }

    /// Its global skills folder, relative to the home folder.
    pub fn global_dir(self) -> &'static str {
        match self {
            Agent::Claude => ".claude/skills",
            Agent::Agents => ".agents/skills",
            Agent::Codex => ".codex/skills",
            Agent::Pi => ".pi/agent/skills",
        }
    }
}

/// The skills folders of a project, relative to its root, in the order the hub prefers to link
/// into them.
pub const PROJECT_DIRS: [&str; 3] = [".claude/skills", ".agents/skills", ".pi/skills"];

/// A place the hub links skills into: an agent's global folder, or a project.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// `global:<agent>` or `project:<root>`: stable across scans.
    pub id: String,
    pub kind: TargetKind,
    /// The folders read for its entries (a project has several).
    pub dirs: Vec<PathBuf>,
    /// The folder a new link goes in.
    pub link_dir: PathBuf,
    /// What its folders hold, in name order.
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TargetKind {
    Global(Agent),
    Project { root: PathBuf },
}

impl Target {
    /// The name the app shows: the agent's, or the project folder's.
    pub fn label(&self) -> String {
        match &self.kind {
            TargetKind::Global(agent) => agent.label().to_owned(),
            TargetKind::Project { root } => root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.display().to_string()),
        }
    }

    /// The short name the matrix's columns use.
    pub fn short_label(&self) -> String {
        match &self.kind {
            TargetKind::Global(agent) => agent.short_label().to_owned(),
            TargetKind::Project { .. } => self.label(),
        }
    }

    pub fn is_global(&self) -> bool {
        matches!(self.kind, TargetKind::Global(_))
    }

    /// The project's root, for a project.
    pub fn root(&self) -> Option<&Path> {
        match &self.kind {
            TargetKind::Project { root } => Some(root),
            TargetKind::Global(_) => None,
        }
    }

    /// Its entry linking the hub skill `skill`, when it has one.
    pub fn link_to(&self, skill: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|e| matches!(&e.state, EntryState::Linked { skill: s } if s == skill))
    }

    /// Whether it links the hub skill `skill`.
    pub fn links(&self, skill: &str) -> bool {
        self.link_to(skill).is_some()
    }

    /// How many hub skills it links.
    pub fn linked_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e.state, EntryState::Linked { .. }))
            .count()
    }

    /// Whether any of its entries is a broken link.
    pub fn has_broken(&self) -> bool {
        self.entries
            .iter()
            .any(|e| matches!(e.state, EntryState::Broken { .. }))
    }
}

/// A folder or link in one of a target's skills folders.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    /// Its skills folder relative to the target's root or home, as `.claude/skills`.
    pub folder: String,
    pub state: EntryState,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EntryState {
    /// A link that leads into the hub, to the skill named.
    Linked { skill: String },
    /// A link whose target is missing or loops.
    Broken { target: PathBuf },
    /// A skill the hub doesn't manage: a folder, or a link leading somewhere else.
    Unmanaged {
        /// Where it really is.
        real: PathBuf,
        is_link: bool,
        /// Its source, when a lock file beside it names one.
        source: Option<Source>,
    },
}

/// Everything the app shows, read from disk at once.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// The hub's folder.
    pub hub: PathBuf,
    /// Its skills' folder, `<hub>/.agents/skills`.
    pub store: PathBuf,
    /// The hub's skills, by group then name.
    pub skills: Vec<HubSkill>,
    /// The global targets, then the projects in the order they were added.
    pub targets: Vec<Target>,
}

impl Snapshot {
    pub fn skill(&self, name: &str) -> Option<&HubSkill> {
        self.skills.iter().find(|s| s.name == name)
    }

    pub fn target(&self, id: &str) -> Option<&Target> {
        self.targets.iter().find(|t| t.id == id)
    }

    /// The targets linking `skill`.
    pub fn links_of(&self, skill: &str) -> usize {
        self.targets.iter().filter(|t| t.links(skill)).count()
    }

    /// Broken links and unmanaged skills, across every target.
    pub fn broken_count(&self) -> usize {
        self.targets
            .iter()
            .flat_map(|t| &t.entries)
            .filter(|e| matches!(e.state, EntryState::Broken { .. }))
            .count()
    }
}

/// Where the hub and the home folder are: the real ones, or a test's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub home: PathBuf,
    pub hub: PathBuf,
}

impl Places {
    /// The hub is `SKILLHUB_HOME`, or `.skillhub` in the home folder; the home folder is
    /// `SKILLHUB_USER_HOME` (a test's), or `HOME`. A test's home gets its own hub too.
    pub fn from_env() -> Self {
        let home = std::env::var_os("SKILLHUB_USER_HOME")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        let hub = std::env::var_os("SKILLHUB_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".skillhub"));
        Self { home, hub }
    }

    /// The hub's skills folder.
    pub fn store(&self) -> PathBuf {
        self.hub.join(".agents/skills")
    }

    /// `path` with the home folder written as `~`.
    pub fn tilde(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }
}

/// Now, in milliseconds since 1970.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
