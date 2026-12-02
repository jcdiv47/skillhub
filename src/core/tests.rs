use std::fs;
use std::path::{Path, PathBuf};

use super::install::{self, Request};
use super::updates::{self, Check, Item, Update};
use super::*;

/// A fresh folder under the system's temporary folder, removed when dropped.
pub(crate) struct Temp(pub PathBuf);

impl Temp {
    pub(crate) fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "skillhub-{tag}-{}-{}",
            std::process::id(),
            now_ms() ^ (tag.len() as u64 * 7919)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(fs::canonicalize(&dir).unwrap())
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn skill(dir: &Path, name: &str, description: &str) {
    fs::create_dir_all(dir.join(name)).unwrap();
    fs::write(
        dir.join(name).join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n"),
    )
    .unwrap();
}

fn places(t: &Temp) -> Places {
    Places {
        home: t.0.join("home"),
        hub: t.0.join("hub"),
    }
}

#[test]
fn parses_commands_repos_and_urls() {
    let r = install::parse("npx skills add mattpocock/skills --skill tdd").unwrap();
    assert_eq!(r, Request { package: "mattpocock/skills".into(), skills: vec!["tdd".into()] });
    let r = install::parse("npx -y skills@latest add vercel-labs/agent-skills -s a b -g -a claude-code -y").unwrap();
    assert_eq!(r.package, "vercel-labs/agent-skills");
    assert_eq!(r.skills, vec!["a".to_owned(), "b".to_owned()]);
    let r = install::parse("https://github.com/anthropics/skills").unwrap();
    assert_eq!(r.package, "https://github.com/anthropics/skills");
    assert!(r.skills.is_empty());
    assert!(install::parse("   ").is_err());
    assert!(install::parse("npx skills add a/b c/d").is_err());
}

#[test]
fn install_args_link_only_into_the_hub() {
    let args = install::install_args("o/r", &["x".into(), "y".into()]);
    assert_eq!(
        args.join(" "),
        "add o/r --skill x --skill y -a codex -y --json"
    );
}

#[test]
fn reads_the_list_the_cli_prints() {
    let out = "\u{1b}[2m│\u{1b}[0m\n│    deploy-to-vercel\n│\n│      Deploy apps to Vercel. Use when\n│      asked to deploy.\n│\n│    web-design-guidelines\n│\n│      Review UI code.\n└  Use --skill <name> to install specific skills\n";
    let listed = install::parse_list(out);
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].name, "deploy-to-vercel");
    assert_eq!(listed[0].description, "Deploy apps to Vercel. Use when asked to deploy.");
    assert_eq!(listed[1].name, "web-design-guidelines");
}

#[test]
fn reads_the_json_report_after_the_box() {
    let out = "│\n◇  Installation Summary\n\n[\n  {\n    \"name\": \"tdd\",\n    \"status\": \"installed\"\n  },\n  {\n    \"name\": \"x\",\n    \"status\": \"failed\",\n    \"error\": \"nope\"\n  }\n]\n";
    let report = install::parse_report(out).unwrap();
    assert_eq!(report.len(), 2);
    assert!(report[0].ok);
    assert!(!report[1].ok);
    assert_eq!(report[1].error.as_deref(), Some("nope"));
}

#[test]
fn scans_links_into_the_hub_broken_links_and_unmanaged_skills() {
    let t = Temp::new("scan");
    let p = places(&t);
    let store = p.store();
    skill(&store, "tdd", "Test first.");
    fs::write(
        p.hub.join("skills-lock.json"),
        r#"{"version":2,"skills":{"tdd":{"source":"mattpocock/skills","commit":"fe3b143d8","sourceType":"github","skillPath":"skills/engineering/tdd/SKILL.md"}}}"#,
    )
    .unwrap();
    let claude = p.home.join(".claude/skills");
    ops::link(&store, "tdd", &claude).unwrap();
    std::os::unix::fs::symlink(p.home.join("nowhere"), claude.join("gone")).unwrap();
    skill(&p.home.join(".agents/skills"), "mine", "Local.");

    let s = scan(&p);
    assert_eq!(s.skills.len(), 1);
    let tdd = &s.skills[0];
    assert_eq!(tdd.description, "Test first.");
    let source = tdd.source.as_ref().unwrap();
    assert_eq!(source.github_repo().as_deref(), Some("mattpocock/skills"));
    assert_eq!(source.skill_dir().as_deref(), Some("skills/engineering/tdd"));
    assert_eq!(source.command("tdd"), "npx skills add mattpocock/skills --skill tdd");

    let claude = s.target("global:claude").unwrap();
    assert!(claude.links("tdd"));
    assert!(claude.has_broken());
    assert_eq!(s.links_of("tdd"), 1);
    let agents = s.target("global:agents").unwrap();
    assert!(matches!(agents.entries[0].state, EntryState::Unmanaged { .. }));
}

#[test]
fn link_and_unlink_never_touch_a_real_folder() {
    let t = Temp::new("link");
    let p = places(&t);
    skill(&p.store(), "tdd", "Test first.");
    let dir = p.home.join(".codex/skills");
    let link = ops::link(&p.store(), "tdd", &dir).unwrap();
    // Linking again keeps the link.
    assert_eq!(ops::link(&p.store(), "tdd", &dir).unwrap(), link);
    ops::unlink(&link, &p.store()).unwrap();
    assert!(!link.exists());

    skill(&dir, "tdd", "Someone else's.");
    assert!(ops::link(&p.store(), "tdd", &dir).is_err());
    assert!(ops::unlink(&dir.join("tdd"), &p.store()).is_err());
    assert!(dir.join("tdd/SKILL.md").exists());
}

#[test]
fn adopting_moves_the_folder_in_and_leaves_a_link() {
    let t = Temp::new("adopt");
    let p = places(&t);
    let project = t.0.join("lofu");
    skill(&project.join(".claude/skills"), "release", "Ship it.");
    fs::write(
        project.join("skills-lock.json"),
        r#"{"version":2,"skills":{"release":{"source":"o/r","sourceType":"github","skillPath":"release/SKILL.md","commit":"abc"}}}"#,
    )
    .unwrap();
    Config::edit(&p.hub, |c| c.projects.push(project.clone())).unwrap();

    let s = scan(&p);
    let target = s.target(&scan::project_id(&project)).unwrap();
    let entry = target.entries[0].clone();
    assert!(matches!(entry.state, EntryState::Unmanaged { .. }));
    ops::adopt(&p, &entry).unwrap();

    let s = scan(&p);
    assert!(s.skill("release").is_some());
    assert_eq!(s.skill("release").unwrap().source.as_ref().unwrap().package, "o/r");
    assert!(s.target(&scan::project_id(&project)).unwrap().links("release"));
}

#[test]
fn repairs_a_broken_link_to_the_hubs_skill() {
    let t = Temp::new("repair");
    let p = places(&t);
    skill(&p.store(), "tdd", "Test first.");
    let dir = p.home.join(".claude/skills");
    fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(t.0.join("old/tdd"), dir.join("tdd")).unwrap();
    let s = scan(&p);
    let entry = s.target("global:claude").unwrap().entries[0].clone();
    ops::repair(&entry, &p.store()).unwrap();
    assert!(scan(&p).target("global:claude").unwrap().links("tdd"));
}

#[test]
fn undo_puts_back_the_copy_kept_before_an_update_its_lock_entry_and_folder_hash() {
    let t = Temp::new("undo");
    let p = places(&t);
    let lock = |commit: &str| {
        format!(
            r#"{{"version":2,"skills":{{"tdd":{{"source":"o/r","commit":"{commit}","sourceType":"github","skillPath":"skills/tdd/SKILL.md","computedHash":"{commit}-hash"}},"other":{{"source":"o/r","commit":"zzz"}}}}}}"#
        )
    };
    skill(&p.store(), "tdd", "Before.");
    fs::write(p.hub.join("skills-lock.json"), lock("aaa")).unwrap();
    let before = scan(&p).skill("tdd").unwrap().source.clone().unwrap();
    assert_eq!(before.folder_hash, None);
    let backup = ops::back_up(&p, "tdd", None).unwrap();
    // The CLI replaces the folder and its lock entry; the app records the version reached.
    skill(&p.store(), "tdd", "After.");
    fs::write(p.hub.join("skills-lock.json"), lock("bbb")).unwrap();
    let reached = Source { folder_hash: Some("bbb".into()), ..before };
    ops::note_update(&p, &backup, "tdd", &reached).unwrap();
    let found = vec![Update {
        skill: "tdd".into(),
        repo: "o/r".into(),
        from: None,
        to: "bbb".into(),
    }];
    assert!(updates::still_pending(found.clone(), &scan(&p)).is_empty());

    ops::undo(&p, &backup).unwrap();
    let s = scan(&p);
    let tdd = s.skill("tdd").unwrap();
    assert_eq!(tdd.description, "Before.");
    assert_eq!(tdd.source.as_ref().unwrap().commit.as_deref(), Some("aaa"));
    assert_eq!(tdd.source.as_ref().unwrap().folder_hash, None);
    // The last check's update applies again; the rest of the lock is as the CLI left it.
    assert_eq!(updates::still_pending(found, &s).len(), 1);
    let text = fs::read_to_string(p.hub.join("skills-lock.json")).unwrap();
    assert!(text.contains("aaa-hash") && text.contains("zzz"));
    assert!(text.find("\"tdd\"").unwrap() < text.find("\"other\"").unwrap());
    assert!(Config::load(&p.hub).history.is_empty());
}

#[test]
fn an_adopted_skill_takes_its_folder_hash_from_the_global_lock() {
    let t = Temp::new("hash");
    let p = places(&t);
    let tree = "474a27d46efb1eff9724a29ae1edc9cd8a75d911";
    fs::create_dir_all(p.home.join(".agents")).unwrap();
    fs::write(
        p.home.join(".agents/.skill-lock.json"),
        format!(
            r#"{{"version":3,"skills":{{"tdd":{{"source":"o/r","sourceType":"github","skillPath":"skills/tdd/SKILL.md","skillFolderHash":"{tree}"}},"else":{{"source":"x/y","sourceType":"github","skillPath":"else/SKILL.md","skillFolderHash":"{tree}"}}}}}}"#
        ),
    )
    .unwrap();
    // The hub's own lock has only the CLI's hash of the files, which GitHub doesn't know.
    fs::create_dir_all(&p.hub).unwrap();
    fs::write(
        p.hub.join("skills-lock.json"),
        r#"{"version":2,"skills":{"else":{"source":"a/b","sourceType":"github","skillPath":"else/SKILL.md","computedHash":"6d838b246d0e35d0b53f4f23f98ba7a1dd561937e64f7d0c7553b0928e376c3e"}}}"#,
    )
    .unwrap();
    skill(&p.store(), "tdd", "x");
    skill(&p.store(), "else", "x");
    Config::edit(&p.hub, |c| {
        c.skills.entry("tdd".into()).or_default().source = Some(config::RecordSource {
            package: "o/r".into(),
            kind: "github".into(),
            skill_path: Some("skills/tdd/SKILL.md".into()),
            ..Default::default()
        });
    })
    .unwrap();
    let s = scan(&p);
    let hash = |n: &str| s.skill(n).unwrap().source.as_ref().unwrap().folder_hash.clone();
    assert_eq!(hash("tdd").as_deref(), Some(tree));
    // Another package's skill of the same name doesn't lend it its hash.
    assert_eq!(hash("else"), None);
}

#[test]
fn reads_githubs_tree_for_each_skills_folder() {
    let item = |name: &str, dir: &str, hash: &str| Item {
        name: name.into(),
        dir: dir.into(),
        hash: Some(hash.into()),
        path: PathBuf::new(),
    };
    let check = Check {
        repo: "o/r".into(),
        git_ref: None,
        skills: vec![
            item("tdd", "skills/tdd", "t1"),
            item("same", "skills/same", "s1"),
            item("gone", "skills/gone", "g1"),
            item("root", "", "r0"),
        ],
    };
    let body = r#"{"sha":"r1","truncated":false,"tree":[
        {"path":"skills","type":"tree","sha":"x"},
        {"path":"skills/tdd","type":"tree","sha":"t2"},
        {"path":"skills/tdd/SKILL.md","type":"blob","sha":"b"},
        {"path":"skills/same","type":"tree","sha":"s1"}]}"#;
    let checked = updates::parse_tree(&check, body).unwrap();
    let got: Vec<(&str, &str)> = checked.updates.iter().map(|u| (u.skill.as_str(), u.to.as_str())).collect();
    assert_eq!(got, [("tdd", "t2"), ("root", "r1")]);
    assert_eq!(checked.updates[0].from.as_deref(), Some("t1"));
    assert_eq!(checked.missing.len(), 1);
    assert!(checked.missing[0].starts_with("gone:"));
    assert!(updates::parse_tree(&check, r#"{"message":"Not Found"}"#).is_err());
    assert_eq!(check.url(), "https://api.github.com/repos/o/r/git/trees/HEAD?recursive=1");
}

#[test]
fn hashes_a_folder_as_git_does() {
    let t = Temp::new("tree");
    let s = t.0.join("s");
    fs::create_dir_all(s.join("scripts")).unwrap();
    fs::create_dir_all(s.join("empty")).unwrap();
    fs::create_dir_all(s.join("b")).unwrap();
    fs::write(s.join("SKILL.md"), "x\n").unwrap();
    fs::write(s.join("scripts/run.sh"), "echo\n").unwrap();
    fs::write(s.join("b.md"), "a").unwrap();
    fs::write(s.join("b/c.md"), "b").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(s.join("scripts/run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    // `git rev-parse HEAD:s` for the same files.
    assert_eq!(
        updates::tree_hash(&s).unwrap().as_deref(),
        Some("b001d13a159d3f9a6a3c40d2e1c8b17026cd4094")
    );
    assert_eq!(updates::tree_hash(&s.join("empty")).unwrap(), None);
}

#[test]
fn lists_skill_md_first_then_folders() {
    let t = Temp::new("files");
    skill(&t.0, "s", "x");
    fs::write(t.0.join("s/a.md"), "a").unwrap();
    fs::create_dir_all(t.0.join("s/scripts")).unwrap();
    fs::write(t.0.join("s/scripts/run.sh"), "echo").unwrap();
    let files = files::list(&t.0.join("s"));
    let rels: Vec<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    assert_eq!(rels, ["SKILL.md", "scripts", "scripts/run.sh", "a.md"]);
}

#[test]
fn the_tree_joins_folders_that_hold_only_a_folder() {
    let t = Temp::new("compact-tree");
    skill(&t.0, "s", "x");
    let s = t.0.join("s");
    fs::create_dir_all(s.join("references/patterns/test-doubles")).unwrap();
    fs::write(s.join("references/glossary.md"), "g").unwrap();
    fs::write(s.join("references/patterns/test-doubles/fakes.md"), "f").unwrap();
    fs::write(s.join("references/patterns/test-doubles/spies.md"), "s").unwrap();
    fs::create_dir_all(s.join("scripts/lib")).unwrap();
    fs::write(s.join("scripts/lib/run.ts"), "r").unwrap();
    let rows: Vec<(String, usize, bool)> = files::tree(&files::list(&s))
        .into_iter()
        .map(|r| (r.label, r.depth, r.is_dir))
        .collect();
    let want: Vec<(String, usize, bool)> = [
        ("SKILL.md", 0, false),
        ("references", 0, true),
        ("patterns / test-doubles", 1, true),
        ("fakes.md", 2, false),
        ("spies.md", 2, false),
        ("glossary.md", 1, false),
        ("scripts / lib", 0, true),
        ("run.ts", 1, false),
    ]
    .into_iter()
    .map(|(l, d, dir)| (l.to_owned(), d, dir))
    .collect();
    assert_eq!(rows, want);
}

#[test]
fn a_few_short_files_fit_as_tabs() {
    let entry = |rel: &str| files::FileEntry { rel: rel.into(), path: rel.into(), depth: 0, is_dir: false };
    let few = [entry("SKILL.md"), entry("deep-modules.md"), entry("scripts/watch.sh")];
    assert!(files::fits_as_tabs(&few.iter().collect::<Vec<_>>()));
    let many: Vec<_> = (0..5).map(|i| entry(&format!("f{i}.md"))).collect();
    assert!(!files::fits_as_tabs(&many.iter().collect::<Vec<_>>()));
    let deep = [entry("SKILL.md"), entry("references/patterns/test-doubles/fakes-vs-mocks.md")];
    assert!(!files::fits_as_tabs(&deep.iter().collect::<Vec<_>>()));
    assert_eq!(files::split_path("a/b/c.md"), ("a/b/", "c.md"));
    assert_eq!(files::split_path("SKILL.md"), ("", "SKILL.md"));
}

#[test]
fn a_skill_that_left_the_hub_leaves_no_source_behind() {
    let t = Temp::new("forget");
    let p = places(&t);
    fs::create_dir_all(&p.hub).unwrap();
    fs::write(
        p.hub.join("skills-lock.json"),
        r#"{"version":2,"skills":{"tdd":{"source":"o/r","commit":"aaa"},"other":{"source":"o/r","commit":"zzz"}}}"#,
    )
    .unwrap();
    Config::edit(&p.hub, |c| {
        c.skills.entry("tdd".into()).or_default().installed_at = Some(1);
    })
    .unwrap();
    ops::forget(&p, "tdd").unwrap();
    // A local skill of the same name, adopted later, has no source.
    skill(&p.store(), "tdd", "Mine.");
    assert!(scan(&p).skill("tdd").unwrap().source.is_none());
    assert!(!Config::load(&p.hub).skills.contains_key("tdd"));
    assert!(fs::read_to_string(p.hub.join("skills-lock.json")).unwrap().contains("other"));
}

#[test]
fn a_skill_with_no_source_takes_the_global_locks_entry_of_its_name() {
    let t = Temp::new("globalsrc");
    let p = places(&t);
    fs::create_dir_all(p.home.join(".agents")).unwrap();
    fs::write(
        p.home.join(".agents/.skill-lock.json"),
        r#"{"version":3,"skills":{"ego":{"source":"c/e","sourceType":"github","skillPath":"skills/ego/SKILL.md","skillFolderHash":"f1ffe63fbdc36b9a32be9a59394854d1e3f4e6f0"}}}"#,
    )
    .unwrap();
    skill(&p.store(), "ego", "x");
    skill(&p.store(), "mine", "x");
    let s = scan(&p);
    let ego = s.skill("ego").unwrap().source.clone().unwrap();
    assert_eq!(ego.package, "c/e");
    assert_eq!(ego.folder_hash.as_deref(), Some("f1ffe63fbdc36b9a32be9a59394854d1e3f4e6f0"));
    assert!(updates::is_checkable(s.skill("ego").unwrap()));
    assert!(s.skill("mine").unwrap().source.is_none());

    // A source the user sets wins over it.
    let mine = Source {
        package: "me/skills".into(),
        kind: "github".into(),
        skill_path: Some("ego/SKILL.md".into()),
        commit: None,
        git_ref: None,
        folder_hash: None,
    };
    ops::set_source(&p, "ego", &mine).unwrap();
    assert_eq!(scan(&p).skill("ego").unwrap().source.as_ref().unwrap().package, "me/skills");
}

#[test]
fn setting_a_source_drops_a_lock_entry_for_another_package() {
    let t = Temp::new("setsrc");
    let p = places(&t);
    skill(&p.store(), "tdd", "x");
    fs::write(
        p.hub.join("skills-lock.json"),
        r#"{"version":2,"skills":{"tdd":{"source":"o/r","sourceType":"github","skillPath":"skills/tdd/SKILL.md"},"other":{"source":"o/r"}}}"#,
    )
    .unwrap();
    let source = Source {
        package: "me/skills".into(),
        kind: "github".into(),
        skill_path: Some("tdd/SKILL.md".into()),
        commit: None,
        git_ref: None,
        folder_hash: None,
    };
    ops::set_source(&p, "tdd", &source).unwrap();
    let s = scan(&p);
    let src = s.skill("tdd").unwrap().source.as_ref().unwrap();
    assert_eq!((src.package.as_str(), src.skill_dir().as_deref()), ("me/skills", Some("tdd")));
    let lock = fs::read_to_string(p.hub.join("skills-lock.json")).unwrap();
    assert!(!lock.contains("\"tdd\"") && lock.contains("other"));
}

#[test]
fn setting_another_folder_of_the_same_package_drops_its_lock_entry_and_found_update() {
    let t = Temp::new("setfolder");
    let p = places(&t);
    skill(&p.store(), "tdd", "x");
    fs::write(
        p.hub.join("skills-lock.json"),
        r#"{"version":2,"skills":{"tdd":{"source":"o/r","sourceType":"github","skillPath":"skills/tdd/SKILL.md"}}}"#,
    )
    .unwrap();
    config::Config::edit(&p.hub, |c| {
        c.found = vec![Update { skill: "tdd".into(), repo: "o/r".into(), from: None, to: "abc".into() }];
    })
    .unwrap();
    let source = Source {
        package: "o/r".into(),
        kind: "github".into(),
        skill_path: Some("other/tdd/SKILL.md".into()),
        commit: None,
        git_ref: None,
        folder_hash: None,
    };
    ops::set_source(&p, "tdd", &source).unwrap();
    let s = scan(&p);
    let src = s.skill("tdd").unwrap().source.as_ref().unwrap();
    assert_eq!(src.skill_dir().as_deref(), Some("other/tdd"));
    assert!(config::Config::load(&p.hub).found.is_empty(), "the old check's update is gone");
}

#[test]
fn reads_a_repository_as_owner_repo_or_url() {
    let r = |s: &str| updates::parse_repo(s);
    assert_eq!(r("me/skills").unwrap(), ("me/skills".into(), None));
    assert_eq!(r("https://github.com/me/skills.git").unwrap(), ("me/skills".into(), None));
    assert_eq!(
        r("https://github.com/me/skills/tree/main/skills/full-send").unwrap(),
        ("me/skills".into(), Some("skills/full-send".into()))
    );
    assert_eq!(
        r("github.com/me/skills/blob/main/full-stop/SKILL.md").unwrap(),
        ("me/skills".into(), Some("full-stop".into()))
    );
    assert!(r("skills").is_err());
    assert!(r("me/sk ills").is_err());
}

#[test]
fn finds_a_skills_folder_in_the_repository_tree() {
    let body = r#"{"sha":"r","tree":[
        {"path":"skills/full-send/SKILL.md","type":"blob","sha":"a"},
        {"path":"skills/full-stop/SKILL.md","type":"blob","sha":"b"},
        {"path":"old/full-stop/SKILL.md","type":"blob","sha":"c"},
        {"path":"README.md","type":"blob","sha":"d"}]}"#;
    let f = |name: &str, folder: Option<&str>| updates::find_skill_folder(body, name, folder);
    assert_eq!(f("full-send", None).unwrap(), "skills/full-send");
    assert!(f("full-stop", None).unwrap_err().contains("2 folders"));
    assert_eq!(f("full-stop", Some("old/full-stop/")).unwrap(), "old/full-stop");
    assert!(f("rex", None).is_err());
    assert!(f("rex", Some("skills/rex")).is_err());
    let root = r#"{"sha":"r","tree":[{"path":"SKILL.md","type":"blob","sha":"a"}]}"#;
    assert_eq!(updates::find_skill_folder(root, "solo", None).unwrap(), "");
}

#[test]
fn edits_at_once_keep_each_others_changes_and_never_replace_an_unreadable_file() {
    let t = Temp::new("edits");
    let hub = t.0.join("hub");
    Config::edit(&hub, |c| c.projects.push("/p".into())).unwrap();
    let threads: Vec<_> = (0..24)
        .map(|i| {
            let hub = hub.clone();
            std::thread::spawn(move || {
                Config::edit(&hub, |c| {
                    c.skills.entry(format!("s{i}")).or_default().installed_at = Some(i);
                })
                .unwrap()
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    let c = Config::load(&hub);
    assert_eq!(c.skills.len(), 24);
    assert_eq!(c.projects, vec![PathBuf::from("/p")]);
    assert_eq!(fs::read_dir(&hub).unwrap().count(), 1, "no temporary files left");

    fs::write(hub.join("skillhub.json"), "{ not json").unwrap();
    assert!(Config::edit(&hub, |c| c.projects.clear()).is_err());
    assert_eq!(fs::read_to_string(hub.join("skillhub.json")).unwrap(), "{ not json");
}

#[test]
fn local_skills_and_skipped_checks_are_not_checked_and_say_why() {
    let t = Temp::new("unchecked");
    let p = places(&t);
    fs::create_dir_all(p.home.join(".agents")).unwrap();
    fs::write(
        p.home.join(".agents/.skill-lock.json"),
        r#"{"version":3,"skills":{"ego":{"source":"c/e","sourceType":"github","skillPath":"skills/ego/SKILL.md"},"tdd":{"source":"m/s","sourceType":"github","skillPath":"skills/tdd/SKILL.md"},"gitty":{"source":"https://example.com/x.git","sourceType":"git"}}}"#,
    )
    .unwrap();
    for name in ["ego", "tdd", "gitty", "mine", "who"] {
        skill(&p.store(), name, "x");
    }
    ops::set_local(&p, "mine", true).unwrap();
    ops::set_skip_checks(&p, "tdd", true).unwrap();
    Config::edit(&p.hub, |c| {
        c.found = vec![
            Update { skill: "tdd".into(), repo: "m/s".into(), from: None, to: "a".into() },
            Update { skill: "ego".into(), repo: "c/e".into(), from: None, to: "b".into() },
        ];
    })
    .unwrap();

    let s = scan(&p);
    let why = |n: &str| updates::unchecked(s.skill(n).unwrap());
    assert_eq!(why("ego"), None);
    assert_eq!(why("tdd"), Some(updates::Unchecked::Off));
    assert_eq!(why("gitty"), Some(updates::Unchecked::NotGitHub));
    assert_eq!(why("mine"), Some(updates::Unchecked::Local));
    assert_eq!(why("who"), Some(updates::Unchecked::NoSource));
    let checked: Vec<String> =
        updates::checks(&s).into_iter().flat_map(|c| c.skills).map(|i| i.name).collect();
    assert_eq!(checked, vec!["ego".to_owned()]);
    // Turning checks off drops the update found for it.
    let pending = updates::still_pending(Config::load(&p.hub).found, &s);
    assert_eq!(pending.iter().map(|u| u.skill.as_str()).collect::<Vec<_>>(), vec!["ego"]);

    // The list shows packages, then local skills, then the ones of no source.
    let order: Vec<&str> = s.skills.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(order, vec!["ego", "gitty", "tdd", "mine", "who"]);

    // A source set later says it isn't local any more.
    let src = Source {
        package: "me/mine".into(),
        kind: "github".into(),
        skill_path: Some("mine/SKILL.md".into()),
        commit: None,
        git_ref: None,
        folder_hash: None,
    };
    ops::set_source(&p, "mine", &src).unwrap();
    assert_eq!(updates::unchecked(scan(&p).skill("mine").unwrap()), None);

    // Unset flags stay out of the file.
    ops::set_skip_checks(&p, "tdd", false).unwrap();
    let text = fs::read_to_string(p.hub.join("skillhub.json")).unwrap();
    assert!(!text.contains("skipChecks") && !text.contains("\"local\""), "{text}");
}
