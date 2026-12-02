//! Whether a skill changed upstream: GitHub's comparison of the commit it was installed from
//! with the repository's head, narrowed to the skill's folder. One request per repository and
//! commit, however many skills it gave.

use serde::{Deserialize, Serialize};

use super::{HubSkill, Snapshot};

/// A file of a skill that changed upstream.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    /// Its path inside the skill.
    pub path: String,
    pub additions: u32,
    pub deletions: u32,
    /// The unified diff GitHub gave, when it gave one.
    pub patch: Option<String>,
}

/// A skill that changed upstream.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub skill: String,
    pub repo: String,
    pub from: String,
    pub to: String,
    pub files: Vec<FileChange>,
}

/// The updates found last time that still apply: the skill is still at the commit they start
/// from.
pub fn still_pending(found: Vec<Update>, snapshot: &Snapshot) -> Vec<Update> {
    found
        .into_iter()
        .filter(|u| {
            snapshot
                .skill(&u.skill)
                .and_then(|k| k.source.as_ref())
                .and_then(|s| s.commit.as_deref())
                == Some(u.from.as_str())
        })
        .collect()
}

impl Update {
    pub fn additions(&self) -> u32 {
        self.files.iter().map(|f| f.additions).sum()
    }

    pub fn deletions(&self) -> u32 {
        self.files.iter().map(|f| f.deletions).sum()
    }
}

/// One request: a repository at a commit, and the skills installed from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub repo: String,
    pub commit: String,
    /// Each skill's name and its folder in the repository.
    pub skills: Vec<(String, String)>,
}

impl Check {
    pub fn url(&self) -> String {
        format!(
            "https://api.github.com/repos/{}/compare/{}...HEAD",
            self.repo, self.commit
        )
    }
}

/// The requests that check every skill installed from GitHub at a known commit.
pub fn checks(snapshot: &Snapshot) -> Vec<Check> {
    let mut out: Vec<Check> = Vec::new();
    for skill in &snapshot.skills {
        let Some((repo, commit, dir)) = checkable(skill) else {
            continue;
        };
        match out.iter_mut().find(|c| c.repo == repo && c.commit == commit) {
            Some(c) => c.skills.push((skill.name.clone(), dir)),
            None => out.push(Check {
                repo,
                commit,
                skills: vec![(skill.name.clone(), dir)],
            }),
        }
    }
    out
}

fn checkable(skill: &HubSkill) -> Option<(String, String, String)> {
    let source = skill.source.as_ref()?;
    Some((source.github_repo()?, source.commit.clone()?, source.skill_dir()?))
}

/// Reads GitHub's comparison into the updates of the check's skills.
pub fn parse_compare(check: &Check, body: &str) -> Result<Vec<Update>, String> {
    let json: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("GitHub answered something else: {e}"))?;
    if let Some(message) = json.get("message").and_then(|m| m.as_str()) {
        return Err(format!("GitHub: {message}"));
    }
    let head = json
        .get("commits")
        .and_then(|c| c.as_array())
        .and_then(|c| c.last())
        .and_then(|c| c.get("sha"))
        .and_then(|s| s.as_str())
        .unwrap_or(&check.commit)
        .to_owned();
    let files = json
        .get("files")
        .and_then(|f| f.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for (skill, dir) in &check.skills {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let changed: Vec<FileChange> = files
            .iter()
            .filter_map(|f| {
                let name = f.get("filename")?.as_str()?;
                let path = name.strip_prefix(&prefix)?;
                let count = |k: &str| f.get(k).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                Some(FileChange {
                    path: path.to_owned(),
                    additions: count("additions"),
                    deletions: count("deletions"),
                    patch: f.get("patch").and_then(|p| p.as_str()).map(str::to_owned),
                })
            })
            .collect();
        if !changed.is_empty() {
            out.push(Update {
                skill: skill.clone(),
                repo: check.repo.clone(),
                from: check.commit.clone(),
                to: head.clone(),
                files: changed,
            });
        }
    }
    Ok(out)
}
