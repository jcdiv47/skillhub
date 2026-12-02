# SkillHub design

The Paper file *Projects / skillhub / SkillHub for Mac* is the source of the screens. This file
keeps the decisions code must follow.

## Target

Desktop (macOS first; Linux and Windows build). One window, a sidebar workspace, the app's own
title bar. Pointer and keyboard; compact density. No mobile or TUI layout.

## Visual language: "mineral"

Limestone ground, weathered-slate ink, one oxidized-copper (verdigris) accent. Colors live only
in `theme.json` (light and dark); code reads them through `theme()` and `ui::theme`.

| Role | Token | Use |
|---|---|---|
| Ground | `background` | Content panes |
| Sidebar | `sidebar` | The sidebar |
| Ink / secondary / tertiary | `foreground`, `muted-foreground`, `faint` | Text levels |
| Hairline | `border` | Pane edges, rows, chips at rest |
| Wash / pressed | `accent`, `pressed` | Hover, press |
| Accent | `primary`, `primary-soft` | The default commit, the linked state, selection |
| Update | `warning`, `warning-soft` | A newer version upstream |
| Broken | `destructive`, `destructive-soft` | Broken links, removing |
| Code | `code` | Command boxes, the file tree |

Type (`ui::theme::size`): 11 caption, 12 small, 13 body, 15 large, 22 title; SF Pro, SF Mono for
paths, commands and commits. Two weights per screen (regular, medium; semibold for titles).

Radii: `radius-sm` 4 (tags, tree rows), `radius` 6 (controls, rows, chips), `radius-lg` 10
(notices, panels, popups), 14 for dialogs. Spacing on the 4 pt scale.

Controls (`src/ui`): `button` (primary, default, ghost, danger; 24 and 28 pt), `icon_button`
(square, tooltip, accessible name), `link_chip` (linked, off, broken, will link, will unlink),
`tag`, `dot`, `checkbox`, `field`, `search_field`, `segmented`, `path_tabs`, `menu_trigger`, `dropdown`,
`split_button`, `menu_item`, `danger_menu_item`, `menu_header`, `tree_item`, `tree_folder`, `modal`, toasts.
Pages never style a base control themselves.

## The skill detail

A skill reads as a document: its header (name, description, where it came from), a one-line
update bar when one waits, one row of where it is linked ("Link…" lists the other places), then
its files. Every file is a tab when there are at most four with short paths; otherwise the tabs
are SKILL.md and the file open, and "All N files" lists the tree, folders holding only a folder
joined (`references / patterns`). Markdown shows rendered, without its frontmatter; other text in a
read-only editor. "Edit in <editor>" opens the file shown; its ▾ picks the editor. Nothing is
edited in the app.

## Motion tokens (`ui::theme::motion`)

`INSTANT` 120 ms (hover wash), `FAST` 180 ms (press, popups opening), `BASE` 240 ms (selection
sliding, toasts). Press scale 0.97, icon buttons 0.95. Ease-out entering, ease-in-out between
places. Reduced motion: no scale, no slide; colors change at once.

## Motion inventory

| Screen | Change | Motion | Reduced motion |
|---|---|---|---|
| All | Hover on any control or row | Wash fades in, `INSTANT`, ease-out | Instant |
| All | Press on a button | Scale 0.97 (icon 0.95) and deeper wash, `FAST`, ease-out | Wash only |
| All | Keyboard focus | Ring appears outside the control, no motion | Same |
| All | Toast arrives / leaves | Rises 8 pt and fades, `BASE`; leaves by fading | Fade only |
| Sidebar | Current page changes | Selected row's fill crossfades, `INSTANT` | Instant |
| Library | Selected skill changes | Row fill crossfades, `INSTANT`; detail pane swaps content | Instant |
| Library | Group collapses / expands | Chevron glyph swaps; rows appear and leave | Same |
| Detail | Another file's tab chosen | The tab row's underline slides to it (spring); the file below is replaced | Jumps |
| Detail | A link chip toggles | Fill, edge and glyph crossfade, `INSTANT`; busy chip dims | Instant |
| Detail | "Link…", "All N files" or the editor menu opens | Grows from the trigger: 0.97 → 1, fade, 4 pt slide, `FAST`; leaves faster; the trigger keeps a wash while open | Appears |
| Detail | A file chosen in "All N files" | It gets a tab beside SKILL.md, underlined; the file below is replaced | Same |
| Add | Dialog opens / closes | Scrim and card fade, native modal fade | No animation |
| Add | Skills listed after a source resolves | List replaces the "Looking…" line | Same |
| Add | Installing | The commit button shows "Adding…" and disables; the result arrives as a toast | Same |
| Updates | Checking | "Check now" disables and says "Checking…" | Same |
| Matrix | A cell toggles | Cell swaps between rest, will-link and will-unlink looks, `INSTANT` | Instant |
| Matrix | Apply | Buttons disable while it runs; toast on finish | Same |
| Project | Adopt / repair / unlink | The row's button disables while it runs; the row moves sections after the read | Same |

## Keyboard

| Keys | Does |
|---|---|
| ⌘N | Add skills… |
| ⌘F | Filter the library |
| ⌘R | Read the hub again |
| ⌘O | Edit the file the detail shows in the editor |
| ⌘1 / ⌘2 / ⌘3 | Library / Updates / Link matrix |
| ⇧⌘U | Check for updates |
| Escape | Close the topmost dialog or menu |

Every control is a semantic `nsh_base` control (button, tab, checkbox, menu item, input) with a
visible focus ring and a name; icon-only buttons have an accessible label and a tooltip.

## Copy

Sentence case, verbs on buttons, nouns for places. Ellipsis on commands that open a dialog
("Add skills…", "Add project…"). Errors say what happened and what to do.
