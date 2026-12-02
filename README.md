# SkillHub

Install agent skills once, in one place, and link them into the folders your agents read.
A desktop app built with [Native Shell](https://nsh.dev) (NSH), in Rust.

- **One copy of each skill.** The hub is `~/.skillhub` (or `$SKILLHUB_HOME`). Skills are
  installed there with the `skills` CLI, run as if the hub were a project:
  `npx skills add <package> --skill <name> -a codex -y`. Each skill lands in
  `~/.skillhub/.agents/skills/<name>`, and the CLI records its source and commit in
  `~/.skillhub/skills-lock.json`. SkillHub's own settings are in `~/.skillhub/skillhub.json`.
- **Updates use the same command.** Running it again in the hub is the update. SkillHub
  checks GitHub for a new version as the CLI does for global skills: GitHub's id for the
  skill's folder, against the one recorded at install (from `~/.agents/.skill-lock.json`
  for adopted skills, or from the hub copy itself when none was recorded). A skill's page
  can also reinstall it. A skill with no recorded source takes the global lock's entry of
  its name, or the GitHub repository you give in **Set source…**. It keeps a copy of the skill before each update so you can undo it.
- **Links, not copies.** Each skill's page has a chip for every place it could be linked:
  the global folders (`~/.claude/skills`, `~/.agents/skills`, `~/.codex/skills`,
  `~/.pi/agent/skills`) and each project you add. A project link goes in its
  `.claude/skills`, `.agents/skills` or `.pi/skills`, whichever it already has. The
  **link matrix** shows every skill against every place, so you can change many links at
  once.
- **Adopt what's already there.** A place's page lists the skills in its folders that the
  hub doesn't manage. **Adopt** moves a skill into the hub and leaves a link where it was.
  If a lock file beside it names a source, the hub keeps that source for updates. Broken
  links can be repaired or removed.
- **Read and open.** The **Files** tab shows a skill's files with syntax colors, and
  Markdown files can switch to a preview. Any file or folder opens in your editor (Zed,
  VS Code, Cursor, …), in Terminal or in Finder.

Keys: ⌘K commands, ⌘N add skills, ⌘F filter, ⌘O open in editor, ⌘R read again,
⌘1–3 pages, ⇧⌘U check for updates.

Node.js (for `npx`) is the only requirement. Set `GITHUB_TOKEN` to raise GitHub's hourly
limit for update checks.

## Develop

```sh
nsh run                     # the app
nsh check                   # cargo check, and the TS test's types
nsh test                    # core tests, headless flows (tests/flows.rs), App.test.tsx
cargo test --test flows -- --ignored   # also runs the real `npx skills add`
nsh package --target macos  # SkillHub.app
```

To install it:

```sh
nsh package --target macos -o build
ditto build/SkillHub.app /Applications/SkillHub.app
```

- `src/core` is the hub without UI: scanning, links, adopting, the CLI and GitHub's
  update check. It is plain Rust, tested as such.
- `src/store.rs` holds the app's state and commands.
- `src/ui` is the app's component library.
- `src/shell.rs` and `src/pages` are the window.
- `DESIGN.md` has the design rules, the list of animations and the keyboard map. The
  screens come from the Paper file *Projects / skillhub / SkillHub for Mac*.

To try it without touching your own skills, point it somewhere else:

```sh
SKILLHUB_USER_HOME=/tmp/fx/home nsh run  # its hub is /tmp/fx/home/.skillhub
SKILLHUB_PAGE=matrix nsh run      # open on a page: updates, matrix, add, palette, target:<id>, skill:<name>
```
