//! A skill's files: listing, counting and reading them.

use std::fs;
use std::path::{Path, PathBuf};

/// Folders a skill's tree leaves out.
const SKIPPED: [&str; 3] = [".git", "node_modules", ".DS_Store"];

/// A file or folder of a skill, in tree order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    /// Its path relative to the skill, with `/`.
    pub rel: String,
    pub path: PathBuf,
    /// How deep it is: 0 at the skill's top.
    pub depth: usize,
    pub is_dir: bool,
}

impl FileEntry {
    /// The last part of its path.
    pub fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel)
    }
}

/// The skill's files and folders: SKILL.md first, then folders and files by name, each folder
/// followed by what it holds. Links are followed, at most six folders deep.
pub fn list(dir: &Path) -> Vec<FileEntry> {
    let mut out = Vec::new();
    walk(dir, "", 0, &mut out);
    out
}

fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<FileEntry>) {
    if depth > 6 {
        return;
    }
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<(String, PathBuf, bool)> = read
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if SKIPPED.contains(&name.as_str()) {
                return None;
            }
            let path = e.path();
            Some((name, path.clone(), path.is_dir()))
        })
        .collect();
    items.sort_by(|a, b| {
        let key = |(name, _, is_dir): &(String, PathBuf, bool)| {
            (depth > 0 || name != "SKILL.md", !is_dir, name.to_lowercase())
        };
        key(a).cmp(&key(b))
    });
    for (name, path, is_dir) in items {
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        out.push(FileEntry {
            rel: rel.clone(),
            path: path.clone(),
            depth,
            is_dir,
        });
        if is_dir {
            walk(&path, &rel, depth + 1, out);
        }
    }
}

/// How many files a skill has, and their size in bytes.
pub fn count(dir: &Path) -> (usize, u64) {
    list(dir)
        .iter()
        .filter(|f| !f.is_dir)
        .fold((0, 0), |(n, bytes), f| {
            (n + 1, bytes + fs::metadata(&f.path).map(|m| m.len()).unwrap_or(0))
        })
}

/// The largest file the viewer shows.
pub const MAX_SHOWN: u64 = 512 * 1024;

/// What the viewer shows for a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Contents {
    Text(String),
    Binary,
    TooLarge(u64),
    Unreadable(String),
}

/// Reads a file for the viewer.
pub fn read(path: &Path) -> Contents {
    match fs::metadata(path) {
        Ok(m) if m.len() > MAX_SHOWN => return Contents::TooLarge(m.len()),
        Err(e) => return Contents::Unreadable(e.to_string()),
        _ => {}
    }
    match fs::read(path) {
        Ok(bytes) if is_text(&bytes) => {
            Contents::Text(String::from_utf8_lossy(&bytes).into_owned())
        }
        Ok(_) => Contents::Binary,
        Err(e) => Contents::Unreadable(e.to_string()),
    }
}

/// Whether bytes read as text: valid UTF-8 with no NUL in the first 8 KB.
pub fn is_text(data: &[u8]) -> bool {
    let head = &data[..data.len().min(8192)];
    !head.contains(&0) && std::str::from_utf8(data).is_ok()
}

/// The editor's language for a file name.
pub fn language(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("md" | "markdown" | "mdx") => "markdown",
        Some("rs") => "rust",
        Some("ts" | "tsx" | "mts") => "typescript",
        Some("js" | "jsx" | "mjs" | "cjs") => "javascript",
        Some("py") => "python",
        Some("sh" | "bash" | "zsh") => "bash",
        Some("json") => "json",
        Some("yaml" | "yml") => "yaml",
        Some("toml") => "toml",
        Some("html" | "htm") => "html",
        Some("css") => "css",
        Some("swift") => "swift",
        Some("go") => "go",
        _ => "text",
    }
}

/// A size as people read it: `9 KB`.
pub fn human_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", (bytes + 512) / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}
