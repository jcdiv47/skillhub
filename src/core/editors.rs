//! The editors "Open in" offers, and opening a path in one.

use std::path::Path;
use std::process::Command;

/// An editor the app knows, by its macOS app name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Editor {
    /// The app's name, as `open -a` takes it.
    pub app: &'static str,
    /// The name the menu shows.
    pub label: &'static str,
}

/// The editors the app knows, in the order the menu lists them.
pub const KNOWN: [Editor; 6] = [
    Editor { app: "Zed", label: "Zed" },
    Editor { app: "Visual Studio Code", label: "Visual Studio Code" },
    Editor { app: "Cursor", label: "Cursor" },
    Editor { app: "Windsurf", label: "Windsurf" },
    Editor { app: "Sublime Text", label: "Sublime Text" },
    Editor { app: "Nova", label: "Nova" },
];

/// The known editors installed here (all of them where it can't tell).
pub fn installed(home: &Path) -> Vec<Editor> {
    if !cfg!(target_os = "macos") {
        return KNOWN.to_vec();
    }
    let found: Vec<Editor> = KNOWN
        .iter()
        .copied()
        .filter(|e| {
            let app = format!("{}.app", e.app);
            Path::new("/Applications").join(&app).exists()
                || home.join("Applications").join(&app).exists()
        })
        .collect();
    if found.is_empty() { KNOWN[..2].to_vec() } else { found }
}

/// The editor to use: the one chosen, if still installed, else the first installed.
pub fn preferred(chosen: Option<&str>, installed: &[Editor]) -> Option<Editor> {
    chosen
        .and_then(|app| installed.iter().find(|e| e.app == app))
        .or_else(|| installed.first())
        .copied()
}

/// Opens `path` in the app `app`. Blocks until the system took it.
pub fn open_in(app: &str, path: &Path) -> Result<(), String> {
    let status = if cfg!(target_os = "macos") {
        Command::new("open").arg("-a").arg(app).arg(path).status()
    } else {
        let cli = match app {
            "Visual Studio Code" => "code".to_owned(),
            "Sublime Text" => "subl".to_owned(),
            other => other.to_lowercase(),
        };
        Command::new(cli).arg(path).status()
    };
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err(format!("{app} didn't open {}.", path.display())),
        Err(e) => Err(format!("Couldn't open {app}: {e}")),
    }
}
