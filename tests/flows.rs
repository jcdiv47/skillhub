//! The app's flows with a user's steps, headless, on a home folder and hub made for each test.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nsh_app_skillhub::{App, AppProps};
use nsh_core::element::Prop;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("skillhub-flow-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dir = fs::canonicalize(&dir).unwrap();
        let f = Self { dir };
        skill(&f.store(), "tdd", "Test first, in small steps.");
        skill(&f.store(), "grill-me", "A relentless interview.");
        fs::write(
            f.hub().join("skills-lock.json"),
            r#"{"version":2,"skills":{"tdd":{"source":"mattpocock/skills","commit":"aaaaaaa1","sourceType":"github","skillPath":"skills/tdd/SKILL.md"}}}"#,
        )
        .unwrap();
        f
    }
    fn home(&self) -> PathBuf {
        self.dir.join("home")
    }
    fn hub(&self) -> PathBuf {
        self.dir.join("hub")
    }
    fn store(&self) -> PathBuf {
        self.hub().join(".agents/skills")
    }
    fn start(&self) -> Headless {
        let home = self.home().display().to_string();
        let hub = self.hub().display().to_string();
        let root = Root::new::<App>(move || AppProps {
            home: Prop::from(Some(home.clone().into())),
            hub: Prop::from(Some(hub.clone().into())),
        });
        let mut config = EngineConfig::new(root);
        config.viewport = Size::new(Points(1280.0), Points(800.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for("All skills").unwrap();
        app.wait_for("mattpocock/skills").unwrap();
        app
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn skill(dir: &Path, name: &str, description: &str) {
    fs::create_dir_all(dir.join(name)).unwrap();
    fs::write(
        dir.join(name).join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\nThe body of {name}.\n"),
    )
    .unwrap();
}

fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

const SOON: Duration = Duration::from_secs(5);

#[test]
fn the_library_shows_the_hub_and_the_selected_skill() -> Result<(), String> {
    let f = Fixture::new("library");
    let mut app = f.start();
    app.wait_for("mattpocock/skills")?;
    app.wait_for("No source")?;
    app.press("text:tdd")?;
    app.wait_for("Test first, in small steps.")?;
    app.wait_for("The body of tdd.")?;
    app.press("text:grill-me")?;
    app.wait_for("text:A relentless interview.")?;
    app.wait_for("The body of grill-me.")?;
    app.wait_for("Where is this skill from?")?;
    app.wait_for("role:button[Set source…]")?;
    // Marking it local moves it to its own group, and the question goes.
    app.press("role:button[Mark as local]")?;
    app.wait_for_gone("Where is this skill from?", std::time::Duration::from_secs(5))?;
    app.wait_for("text:Local")?;
    Ok(())
}

#[test]
fn a_skills_few_files_are_tabs_and_read_in_place() -> Result<(), String> {
    let f = Fixture::new("tabs");
    let tdd = f.store().join("tdd");
    fs::write(tdd.join("deep-modules.md"), "# Deep modules\n\nHide the complexity.\n").unwrap();
    fs::create_dir_all(tdd.join("scripts")).unwrap();
    fs::write(tdd.join("scripts/watch.sh"), "echo watching\n").unwrap();
    let mut app = f.start();
    app.press("text:tdd")?;
    app.wait_for("The body of tdd.")?;
    app.press("label:deep-modules.md")?;
    app.wait_for("Hide the complexity.")?;
    // Edited elsewhere to the same size: ⌘R still shows the new text.
    fs::write(tdd.join("deep-modules.md"), "# Deep modules\n\nShow the simplicity.\n").unwrap();
    app.press_key("cmd+r")?;
    app.wait_for("Show the simplicity.")?;
    app.press("label:scripts/watch.sh")?;
    app.wait_for("label:scripts/watch.sh")?;
    app.wait_for_gone("Show the simplicity.", SOON)?;
    Ok(())
}

#[test]
fn many_files_are_in_the_file_picker() -> Result<(), String> {
    let f = Fixture::new("picker");
    let deep = f.store().join("tdd/references/patterns/test-doubles");
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("fakes-vs-mocks.md"), "Prefer a fake when it has state.\n").unwrap();
    for i in 0..5 {
        fs::write(f.store().join(format!("tdd/note-{i}.md")), format!("Note {i}.\n")).unwrap();
    }
    let mut app = f.start();
    app.press("text:tdd")?;
    app.wait_for("The body of tdd.")?;
    app.press("role:button[All 7 files]")?;
    app.wait_for("text:references / patterns / test-doubles")?;
    app.press("label:fakes-vs-mocks.md")?;
    app.wait_for("Prefer a fake when it has state.")?;
    // The file open gets a tab of its own beside SKILL.md.
    app.wait_for("label:references/patterns/test-doubles/fakes-vs-mocks.md")?;
    app.press("label:SKILL.md")?;
    app.wait_for("The body of tdd.")?;
    Ok(())
}

#[test]
fn a_chip_links_the_skill_into_an_agents_folder_and_back() -> Result<(), String> {
    let f = Fixture::new("chip");
    let mut app = f.start();
    app.press("text:tdd")?;
    app.wait_for("Nowhere yet")?;
    app.press("role:button[Link…]")?;
    app.press("role:menuitem[Codex]")?;
    app.wait_for("label:Codex, linked")?;
    let link = f.home().join(".codex/skills/tdd");
    assert!(is_link(&link), "the link is made");
    assert_eq!(fs::canonicalize(&link).unwrap(), f.store().join("tdd"));

    app.press("label:Codex, linked")?;
    app.wait_for_gone("label:Codex, linked", SOON)?;
    assert!(!link.exists() && !is_link(&link), "the link is gone");
    assert!(f.store().join("tdd/SKILL.md").exists(), "the skill stays");
    Ok(())
}

#[test]
fn a_skill_outside_the_hub_is_adopted_and_linked_where_it_was() -> Result<(), String> {
    let f = Fixture::new("adopt");
    skill(&f.home().join(".agents/skills"), "write-swift", "Swift the way Apple writes it.");
    let mut app = f.start();
    app.press("text:Agents >> nth=0")?;
    app.wait_for("Not in the hub")?;
    app.press("role:button[Adopt]")?;
    app.wait_for_gone("Not in the hub", SOON)?;
    let old = f.home().join(".agents/skills/write-swift");
    assert!(is_link(&old), "a link is left where it was");
    assert!(f.store().join("write-swift/SKILL.md").is_file(), "the folder is in the hub");
    app.press("text:All skills")?;
    app.wait_for("write-swift")?;
    Ok(())
}

#[test]
fn a_broken_link_is_repaired_to_the_hubs_skill() -> Result<(), String> {
    let f = Fixture::new("repair");
    let dir = f.home().join(".claude/skills");
    fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(f.dir.join("old/tdd"), dir.join("tdd")).unwrap();
    let mut app = f.start();
    app.press("text:Claude Code >> nth=0")?;
    app.wait_for("Broken links")?;
    app.press("role:button[Repair]")?;
    app.wait_for_gone("Broken links", SOON)?;
    assert_eq!(fs::canonicalize(dir.join("tdd")).unwrap(), f.store().join("tdd"));
    Ok(())
}

#[test]
fn the_matrix_marks_changes_and_applies_them_together() -> Result<(), String> {
    let f = Fixture::new("matrix");
    let mut app = f.start();
    app.press("text:Link matrix")?;
    app.wait_for("label:tdd in Pi, not linked")?;
    app.press("label:tdd in Pi, not linked")?;
    app.press("label:grill-me in Claude, not linked")?;
    app.wait_for("Apply 2 changes")?;
    assert!(!f.home().join(".pi/agent/skills/tdd").exists(), "nothing changes before Apply");
    app.press("Apply 2 changes")?;
    app.wait_for("label:tdd in Pi, linked")?;
    app.wait_for("label:grill-me in Claude, linked")?;
    assert!(is_link(&f.home().join(".pi/agent/skills/tdd")));
    assert!(is_link(&f.home().join(".claude/skills/grill-me")));
    Ok(())
}

#[test]
fn the_add_dialog_explains_what_it_cannot_read() -> Result<(), String> {
    let f = Fixture::new("add");
    let mut app = f.start();
    app.press("role:button[Add]")?;
    app.wait_for("Add skills")?;
    app.press("role:button[Find skills]")?;
    app.wait_for("text:/Paste a command/")?;
    Ok(())
}

/// Runs the real `npx skills add` (network): `cargo test --test flows -- --ignored`.
#[test]
#[ignore]
fn adds_a_skill_with_the_cli_and_links_it() -> Result<(), String> {
    let f = Fixture::new("install");
    let mut app = f.start();
    app.press("role:button[Add]")?;
    app.type_text("text:npx skills add owner/repo", "npx skills add mattpocock/skills --skill handoff")?;
    app.press("role:button[Find skills]")?;
    app.wait_until("the list", Duration::from_secs(120), |s| s.shows("Add 1 skill"))?;
    app.press("Add 1 skill")?;
    app.wait_until("the install", Duration::from_secs(180), |_| f.store().join("handoff/SKILL.md").is_file())?;
    app.wait_until("the links", Duration::from_secs(10), |_| is_link(&f.home().join(".claude/skills/handoff")))?;
    let lock = fs::read_to_string(f.hub().join("skills-lock.json")).unwrap();
    assert!(lock.contains("\"handoff\""), "the CLI recorded it");
    Ok(())
}

#[test]
fn the_palette_links_the_selected_skill() -> Result<(), String> {
    let f = Fixture::new("palette");
    let mut app = f.start();
    app.press("text:tdd")?;
    app.press_key("cmd+k")?;
    app.wait_for("Link tdd into Pi")?;
    app.press("Link tdd into Pi")?;
    app.wait_until("the link", SOON, |_| is_link(&f.home().join(".pi/agent/skills/tdd")))?;
    Ok(())
}

/// "Edit in <editor>" and ⌘O hand the editor the file the detail shows: a stand-in `open`
/// (first on PATH) writes down what it was asked to open.
#[test]
fn edit_opens_the_file_shown() -> Result<(), String> {
    let f = Fixture::new("edit");
    let tdd = f.store().join("tdd");
    fs::write(tdd.join("deep-modules.md"), "# Deep modules\n\nHide the complexity.\n").unwrap();
    fs::create_dir_all(tdd.join("scripts")).unwrap();
    fs::write(tdd.join("scripts/watch.sh"), "echo watching\n").unwrap();
    let deep = tdd.join("references/patterns/test-doubles");
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("fakes-vs-mocks.md"), "Prefer a fake when it has state.\n").unwrap();

    let bin = f.dir.join("bin");
    let log = f.dir.join("opened.log");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("open"), format!("#!/bin/sh\nfor a in \"$@\"; do last=\"$a\"; done\necho \"$last\" >> '{}'\n", log.display())).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(bin.join("open"), fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    // SAFETY: no other test of this binary reads PATH or runs `open` while this one runs.
    unsafe { std::env::set_var("PATH", path) };

    let opened = |n: usize| -> Option<String> {
        let text = fs::read_to_string(&log).ok()?;
        let lines: Vec<&str> = text.lines().collect();
        (lines.len() >= n).then(|| lines[n - 1].to_owned())
    };
    let mut app = f.start();
    app.press("text:tdd")?;
    app.wait_for("The body of tdd.")?;
    // The app's work runs while the test waits on it; a file appearing changes nothing on
    // screen, so wait in short steps and look at the log between them.
    let wait_opened = |app: &mut Headless, n: usize| -> Result<String, String> {
        let start = std::time::Instant::now();
        while start.elapsed() < SOON {
            if let Some(got) = opened(n) {
                return Ok(got);
            }
            let _ = app.wait_until("a moment", Duration::from_millis(50), |_| false);
        }
        Err(format!("the editor wasn't asked to open file #{n}"))
    };
    let expect = |app: &mut Headless, n: usize, rel: &str| -> Result<(), String> {
        let got = wait_opened(app, n)?;
        assert_eq!(Path::new(&got), tdd.join(rel), "open #{n} got {got}");
        Ok(())
    };

    // SKILL.md, shown first.
    app.press("text:/^Edit in /")?;
    expect(&mut app, 1, "SKILL.md")?;
    // A file chosen in the picker (6 files: SKILL.md and the rest in "All 4 files").
    app.press("role:button[/^All \\d+ files$/]")?;
    app.press("label:fakes-vs-mocks.md")?;
    app.wait_for("Prefer a fake when it has state.")?;
    app.press("text:/^Edit in /")?;
    expect(&mut app, 2, "references/patterns/test-doubles/fakes-vs-mocks.md")?;
    // ⌘O opens the same file.
    app.press_key("cmd+o")?;
    expect(&mut app, 3, "references/patterns/test-doubles/fakes-vs-mocks.md")?;
    // Back to SKILL.md by its tab.
    app.press("label:SKILL.md")?;
    app.wait_for("The body of tdd.")?;
    app.press("text:/^Edit in /")?;
    expect(&mut app, 4, "SKILL.md")?;
    // Another skill opens on its own SKILL.md.
    app.press("text:grill-me")?;
    app.wait_for("The body of grill-me.")?;
    app.press("text:/^Edit in /")?;
    let got = wait_opened(&mut app, 5)?;
    assert_eq!(Path::new(&got), f.store().join("grill-me/SKILL.md"));
    Ok(())
}
