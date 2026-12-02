//! Installing and updating with the `skills` CLI: reading what the user pasted, finding `npx`,
//! running it in the hub, and reading what it printed.
//!
//! The hub is a project to the CLI: `npx skills add <package> --skill <name> -a codex -y` run
//! in it puts the skill in `<hub>/.agents/skills/<name>` (Codex reads that folder, so no other
//! agent's folder is touched) and its source and commit in `<hub>/skills-lock.json`. Running the
//! same command again is an update.

use std::path::{Path, PathBuf};
use std::process::Command;

/// What to install: a package and the skills chosen from it (none: all of them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub package: String,
    pub skills: Vec<String>,
}

/// Reads what the user pasted: a whole `npx skills add …` command, `owner/repo`, a URL or a
/// folder. Options the hub decides itself (`-g`, `-a`, `-y`, `--copy`) are dropped.
pub fn parse(input: &str) -> Result<Request, String> {
    let words = split_words(input.trim());
    let mut words = words.iter().map(String::as_str).peekable();
    // `npx [-y] skills[@version] add`, any part of it.
    if words.peek() == Some(&"npx") {
        words.next();
        while words.peek().is_some_and(|w| w.starts_with('-')) {
            words.next();
        }
    }
    if words.peek().is_some_and(|w| *w == "skills" || w.starts_with("skills@")) {
        words.next();
    }
    if words.peek().is_some_and(|w| *w == "add" || *w == "a") {
        words.next();
    }
    let mut package = None;
    let mut skills = Vec::new();
    while let Some(word) = words.next() {
        match word {
            "-s" | "--skill" => {
                while let Some(name) = words.next_if(|w| !w.starts_with('-')) {
                    if name != "*" {
                        skills.extend(name.split(',').filter(|n| !n.is_empty()).map(str::to_owned));
                    }
                }
            }
            "-a" | "--agent" | "--rename" | "--metadata" | "--subagent" => {
                words.next();
            }
            w if w.starts_with("--skill=") => skills.push(w["--skill=".len()..].to_owned()),
            w if w.starts_with('-') => {}
            w if package.is_none() => package = Some(w.to_owned()),
            w => return Err(format!("Unexpected \u{201c}{w}\u{201d}: give one package.")),
        }
    }
    let package = package.ok_or("Paste a command, owner/repo, a GitHub URL or a folder.")?;
    Ok(Request { package, skills })
}

/// Splits a command line into words, keeping quoted parts together.
fn split_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut any = false;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            (None, c) => word.push(c),
        }
    }
    if any || !word.is_empty() {
        out.push(word);
    }
    out
}

/// The CLI's arguments that list a package's skills.
pub fn list_args(package: &str) -> Vec<String> {
    vec!["add".into(), package.into(), "--list".into()]
}

/// The CLI's arguments that install (or update) `skills` from `package` into the hub.
pub fn install_args(package: &str, skills: &[String]) -> Vec<String> {
    let mut args = vec!["add".into(), package.into()];
    for s in skills {
        args.push("--skill".into());
        args.push(s.clone());
    }
    args.extend(["-a", "codex", "-y", "--json"].map(String::from));
    args
}

/// A skill a package offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub description: String,
}

/// Reads the skills `skills add <package> --list` printed: each name indented four spaces in
/// the box, its description six.
pub fn parse_list(output: &str) -> Vec<Listed> {
    let mut out: Vec<Listed> = Vec::new();
    for line in strip_ansi(output).lines() {
        let Some(rest) = line.strip_prefix('│') else {
            continue;
        };
        let indent = rest.len() - rest.trim_start().len();
        let text = rest.trim();
        if text.is_empty() {
            continue;
        }
        match indent {
            4 if !text.contains(' ') => out.push(Listed {
                name: text.to_owned(),
                description: String::new(),
            }),
            6.. => {
                if let Some(last) = out.last_mut() {
                    if !last.description.is_empty() {
                        last.description.push(' ');
                    }
                    last.description.push_str(text);
                }
            }
            _ => {}
        }
    }
    out
}

/// What the CLI reported for one skill of an install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub name: String,
    pub ok: bool,
    pub error: Option<String>,
}

/// Reads the JSON report `--json` prints last.
pub fn parse_report(stdout: &str) -> Result<Vec<Installed>, String> {
    let text = strip_ansi(stdout);
    let start = text
        .rfind("\n[")
        .map(|i| i + 1)
        .or_else(|| text.starts_with('[').then_some(0))
        .ok_or_else(|| last_lines(&text))?;
    let json: serde_json::Value =
        serde_json::from_str(text[start..].trim()).map_err(|_| last_lines(&text))?;
    let items = json.as_array().ok_or_else(|| last_lines(&text))?;
    Ok(items
        .iter()
        .map(|item| {
            let field = |k: &str| item.get(k).and_then(|v| v.as_str()).map(str::to_owned);
            let status = field("status").unwrap_or_default();
            Installed {
                name: field("name").unwrap_or_default(),
                ok: status == "installed" || status == "updated",
                error: field("error"),
            }
        })
        .collect())
}

/// The last lines of what a command printed, for an error message.
pub fn last_lines(output: &str) -> String {
    let lines: Vec<&str> = output
        .lines()
        .map(|l| l.trim_start_matches(['│', '◇', '●', '■', '└', ' ']).trim())
        .filter(|l| !l.is_empty())
        .collect();
    let start = lines.len().saturating_sub(3);
    lines[start..].join(" ")
}

/// Text without its terminal colors.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// `npx`, and the `PATH` to run it with (its folder first, so it finds `node`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Npx {
    pub path: PathBuf,
    pub env_path: String,
}

/// Finds `npx`: on `PATH`, in the usual install folders, or as the login shell finds it (an app
/// opened from the Finder gets a short `PATH`).
pub fn find_npx(home: &Path) -> Option<Npx> {
    let path_var = std::env::var("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path_var).collect();
    dirs.extend(
        [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/bin",
        ]
        .map(PathBuf::from),
    );
    dirs.extend(
        [".volta/bin", ".local/share/mise/shims", ".asdf/shims", ".local/share/fnm/aliases/default/bin", ".nix-profile/bin"]
            .map(|d| home.join(d)),
    );
    if let Ok(read) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        let mut versions: Vec<PathBuf> = read.flatten().map(|e| e.path().join("bin")).collect();
        versions.sort();
        dirs.extend(versions.into_iter().rev());
    }
    let found = dirs
        .iter()
        .map(|d| d.join("npx"))
        .find(|p| p.is_file())
        .or_else(from_login_shell);
    let path = found?;
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let env_path = std::env::join_paths(std::iter::once(dir).chain(std::env::split_paths(&path_var)))
        .ok()?
        .to_string_lossy()
        .into_owned();
    Some(Npx { path, env_path })
}

fn from_login_shell() -> Option<PathBuf> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let out = Command::new(shell)
        .args(["-l", "-c", "command -v npx"])
        .output()
        .ok()?;
    let path = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    path.is_file().then_some(path)
}

/// What a run of the CLI printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs `npx -y skills@latest <args>` in `dir`. Blocks: call it off the UI thread.
pub fn run(npx: &Npx, args: &[String], dir: &Path) -> Result<Run, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let out = Command::new(&npx.path)
        .args(["-y", "skills@latest"])
        .args(args)
        .current_dir(dir)
        .env("PATH", &npx.env_path)
        .env("DO_NOT_TRACK", "1")
        .env("DISABLE_TELEMETRY", "1")
        .env("FORCE_COLOR", "0")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("Couldn't run npx: {e}"))?;
    Ok(Run {
        ok: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}
