# Talcum — Project Plan

Living document: vision, key decisions, and roadmap. Update it as work lands
(tick roadmap items, add decisions to the log, record new open questions).

## Vision

A focused, local-first markdown editor for **long-form writing** — novels,
non-fiction, screenplays-in-prose. Think Obsidian's openness and plain files,
crossed with Scrivener's manuscript structure, without either's sprawl.

### Principles

1. **Never lose words.** Autosave, atomic writes, trash instead of delete,
   snapshots. Data safety beats every other feature.
2. **Plain, open files.** A project is a folder of markdown plus one JSON
   manifest. Readable, diffable, git-friendly, usable without Talcum.
3. **Writing first.** The editor is the product. Distraction-free by default;
   structure and metadata stay out of the way until asked for.
4. **Local and private.** No accounts, no cloud dependency, works offline.
5. **Linux first, cross-platform capable.** Primary target is Linux; avoid
   choices that would block macOS/Windows later.

## Architecture (summary)

- **Shell:** Tauri 2 (Rust backend, system webview — WebKitGTK on Linux).
- **Frontend:** SvelteKit (SPA, static adapter) + Svelte 5 runes + TypeScript.
- **Editor:** CodeMirror 6 with markdown language support.
- **Backend responsibilities:** all filesystem access, project format,
  word counting at open time, future search/export.

### Project format (v1)

```text
my-novel/
  talcum.json      { version, title, wordGoal, dailyGoal, sessionGoal, settings: { theme, font, fontSize, lineWidth, focusUnit, livePreview, sceneHeading, language }, backup: { folder, intervalMinutes }, export: { format, author, contact, titlePage, frontMatter, sceneBreak, sceneTitles, lineBreaks, smartQuotes, paper, excluded }, chapters: [{ id, title, scenes: [{ id, title, file, synopsis, status, pov, tags }] }], sketches: [scene] }
  scenes/<id>.md   one markdown file per scene (file name is a uuid, title lives in manifest)
  notes/<folder>/<Title>.md   notes, named by title (Characters, Places, Research, or any other folder)
  .trash/          deleted scenes and notes (+ `<name>.json` origin sidecar), conflict versions, pruned snapshots; prefixed with a unix timestamp
  .talcum/history.json   { version, days: { "YYYY-MM-DD": { words } } } — net words typed per local day
  .talcum/dictionary.txt project spellcheck words, one per line (sorted, deduped)
  .talcum/reviews.json   { version, scenes: { <file>: { created, model, quick, findings } }, dismissed } — latest AI review per scene
  .talcum/snapshots/<scene-stem>/<unix-ms>.md   scene snapshots (verbatim text) + index.json { version, snapshots: [{ id, created, kind, label, words }] }
```

Scene file names are opaque ids so renames/reorders only touch the manifest.
Notes are the opposite: the file name is the title and there is no manifest entry.

## Decision log

| Date | Decision | Rationale |
|---|---|---|
| 2026-12-21 | Tauri 2 + web frontend over Flutter / egui / iced / Slint | Text editing quality (IME, spellcheck, selection, large docs) is the core of the app; mature web editors are far ahead of native-rendered toolkits. Tauri keeps binaries small vs Electron. |
| 2026-12-21 | CodeMirror 6 (markdown source editing) over ProseMirror/TipTap (WYSIWYG) | Markdown-on-disk is a principle; CM6 is proven (Obsidian), virtualized for long docs, and supports live-preview-style decorations later. |
| 2026-12-21 | Svelte 5 for UI | Small runtime, minimal boilerplate, good fit for a single-window app. |
| 2026-12-21 | Chapters → scenes, two fixed levels | Matches how most novelists structure work; simpler than arbitrary trees. Parts/acts: see 2026-12-25. |
| 2026-12-21 | Enable WebKitGTK native spellcheck via `webkit2gtk` crate | Off by default in WebKitGTK and not exposed by wry. Uses system enchant/hunspell dictionaries. Electron fallback no longer needed. |
| 2026-12-21 | Atomic writes (temp file + fsync + rename) for all saves | Principle 1. |
| 2026-12-21 | Per-project data split: small settings (goals, language) in `talcum.json`; growing data (writing history, custom dictionary) in `.talcum/` | Keeps the manifest small and its diffs meaningful, since it is rewritten on every binder change. |
| 2026-12-21 | Appearance settings (theme, font, size, line width) stored per project in `talcum.json` for now | Simplest first step; an app-wide defaults/override layer is a planned follow-up. Values are free-form strings/numbers validated by the frontend so a manifest never fails to load over a setting. |
| 2026-12-21 | Per-project dictionary via Enchant redirection: `ENCHANT_CONFIG_DIR` points at a per-process temp folder whose word list is rebuilt from the project's words plus the user's global list | Keeps native WebKitGTK spellcheck (underlines, suggestions). Enchant 2.8 reads the word list on each dictionary request, so resetting the webview's languages reloads it; an open dictionary only picks up additions. "Learn Spelling" words are synced back into the project. Linux-only; other platforms will need their own approach (or an own-spellchecker, e.g. `spellbook`). |
| 2026-12-21 | External changes: `notify` watcher on `scenes/` + content hashes of what Talcum last read/wrote; saves refused on mismatch | Hashes (not mtimes) make Talcum's own atomic writes invisible to the watcher and catch changes that race a save. Conflicts keep both versions: the user picks one and the other is stashed in `.trash/`, honouring "never lose words" without a line-level merge. |
| 2026-12-21 | Importer splits with `pulldown-cmark` but detects front matter itself | pulldown-cmark's YAML metadata option recognises a block after *any* `---` (no start-of-file check), which would swallow a chapter that begins right after a break. Front matter is only accepted at the top of the file and only if every line looks like YAML. |
| 2026-12-21 | Snapshots are full plain-text copies in `.talcum/snapshots/`, not diffs or git objects | Scenes are small; full copies stay readable without Talcum and can't be corrupted by a broken delta chain. Automatic ones are deduplicated and capped (30 per scene, extras to `.trash/`). |
| 2026-12-21 | Snapshot comparison uses `@codemirror/merge` side by side | Same editor stack; word-level highlighting and per-change revert allow restoring one passage rather than the whole scene. |
| 2026-12-21 | Backups are dated full copies in a user-chosen folder, not git commits | Doesn't assume git is installed or understood, works with any drive or synced folder, and each backup is a complete project readable without Talcum. Git could be added later as a separate option. |
| 2026-12-21 | Old backups are thinned out by real deletion | The one exception to "never delete": they are Talcum's own redundant copies and would otherwise grow without limit. Only dated folders beside a `talcum-backups.json` marker are ever removed. |
| 2026-12-22 | Project search is a plain scan with the `regex` crate, not an index (`tantivy`) | A novel is a few MB, so a scan is fast enough, always current, and leaves nothing to keep in sync. |
| 2026-12-24 | Notes are `notes/<folder>/<Title>.md`, listed from disk rather than in the manifest | Readable without Talcum, and `[[Title]]` links will also work in Obsidian. Files added or renamed elsewhere simply show up. The cost: renaming a note has to update links to it. |
| 2026-12-24 | Renames rewrite links; in scenes the shown text is kept (`[[Mara]]` → `[[Mara Berg\|Mara]]`) | Renaming a note must not change the prose. To change the name in the text as well, use project-wide replace. |
| 2026-12-24 | Export runs the installed Pandoc rather than bundling it or writing DOCX/EPUB ourselves | Pandoc handles footnotes, tables and valid EPUB packaging; bundling adds over 100 MB. Markdown export needs nothing installed. Revisit for Flatpak, where system programs aren't reachable. |
| 2026-12-24 | PDF is the exported DOCX converted by LibreOffice, not Pandoc with a LaTeX engine | One definition of manuscript format, so PDF and DOCX match; LibreOffice is far more common on writers' machines than LaTeX. |
| 2026-12-24 | Binder is a book → chapter → scene tree; folds are kept in `localStorage`, not the project | Folding is a view preference, so it shouldn't change project files or show up in diffs. Row actions moved from hover buttons to a menu and keys, leaving room for more. Structure follows `docs/mockup_main.png`; colours stay with the themes. |
| 2026-12-24 | AI is an optional reviewer behind an OpenAI-compatible endpoint; it only comments | Keeps principle 4: off by default, works with a local server, and sends a scene only on request. Not writing to the manuscript keeps principle 1 simple. |
| 2026-12-24 | The AI endpoint is an app setting and its key is in the system keyring, not in `talcum.json` | Projects are shared and backed up; a project must not carry a key or choose where text is sent. |
| 2026-12-24 | Findings quote the text instead of giving line numbers | Models are poor at positions. Quotes can be located, go stale visibly when the text changes, and expose invented findings. |
| 2026-12-25 | Views are switched from a rail of icons; the status bar only has what concerns the open scene | Navigation was split between the binder's menu, which search and notes hid, and status bar toggles. |
| 2026-12-25 | No parts or multiple books for now | Two levels are enough for current use; keeps the binder and scene headings simple. |
| 2026-12-25 | Sketches are scenes in a `sketches` list in the manifest, with their text in `scenes/` | Giving a sketch a place in the book only changes the manifest, so its snapshots, review and details stay with it. The cost: a version of Talcum from before sketches drops the list when it saves (the files stay in `scenes/`). |
| 2026-12-25 | Opening something reuses one temporary tab, until it is edited or kept | Reading through a book would otherwise leave a tab per scene. Tabs are kept in `localStorage`, as folds are: what is open is about this computer, not the project. |
| 2026-12-27 | App identifier `io.github.arctius1024.talcum-edit` instead of `dev.talcum.app` | Flathub allows neither identifiers ending in `.app` nor domains the author doesn't control. Changed before the first release, while only one installation has to be moved. |
| 2026-12-27 | GPL-3.0-or-later | Modified versions that are distributed stay open source. |
| 2026-12-27 | AppImage, deb and rpm through GitHub Releases first; Flathub later | Flathub doesn't accept manifests made with AI help, so that one is written by hand. |
| 2026-12-27 | The AppImage bundles Enchant's Hunspell plugin and a patched path to it | Enchant looks for plugins at an absolute path of the build machine; without this there is no spellchecking on distributions that keep them elsewhere. |
| 2026-12-27 | One running Talcum, with one window | Needed for the desktop to recognise the window by its ID, and keeps a project from being open twice. The cost: no two projects side by side. |
| 2026-12-27 | Own hand-over between instances instead of `tauri-plugin-single-instance` | The plugin doesn't pass on the launcher's activation token, so on Wayland the window would not come to the front. |
| 2026-12-21 | Live-preview markdown on by default, raw source as a setting | Matches writer expectations (Obsidian); markdown stays on disk either way. |

## Roadmap

### Phase 0 — Scaffold ✅

- [x] Tauri + SvelteKit + CodeMirror 6 skeleton
- [x] Project open/create, manifest, scene files, trash
- [x] Binder: chapters/scenes, add, rename, reorder (buttons), delete
- [x] Autosave (debounced + on switch + on close), save status indicator
- [x] Word counts: scene, chapter, project total, session delta
- [x] Typewriter mode, hide-binder focus mode, keyboard shortcuts
- [x] Native spellcheck on Linux

### Phase 1 — Writing core ✅

- [x] Project word-count goal editor (manifest field exists) + progress display
- [x] Session goal / daily target, persisted writing history (words per day)
- [x] Scene metadata: synopsis (field exists), status (draft/revised/final), POV, tags
- [x] Drag-and-drop reordering in the binder
- [x] Settings: font, size, line width, theme (light/dark/sepia), persisted (per project for now)
- [x] Focus mode: dim all but current paragraph/sentence
- [x] Live-preview markdown (hide markers off the cursor line, Obsidian-style)
- [x] Per-project custom dictionary (character/place names) + language setting
- [x] Detect external changes to scene files (watcher) and reload/merge safely

### Phase 1.5 — Import an existing manuscript ✅

- [x] Import a single markdown file (e.g. an Obsidian manuscript) into a new
  project, one chapter per `---` section

Plan:

- **The source file is never modified.** It is opened read-only, once per
  preview/import; nothing is written outside the new project folder.
- **Splitting.** Parse with `pulldown-cmark` (offset iterator, YAML metadata
  blocks enabled). Chapter boundaries are top-level thematic breaks written
  with `-` (`---`, `- - -`); because these come from a real CommonMark parser,
  `---` inside fenced code, setext heading underlines (`Title` + `---` on the
  next line) and front matter never split. `***` / `___` breaks stay in the
  text. Each chapter is the exact source text between boundaries (byte for
  byte), trimmed of surrounding blank lines; empty sections (e.g. a trailing
  `---`) are skipped. A file with no separators becomes one chapter.
- **Chapters and scenes.** One scene per chapter ("Scene 1"). Further splitting
  is done in Talcum afterwards.
- **Titles.** If a chapter's first non-blank line is a heading (ATX or setext,
  any level), its plain text becomes the chapter title (`# *The* Storm` →
  "The Storm") and the heading plus following blank lines are removed from the
  scene. Otherwise "Chapter N", with the text untouched.
- **Front matter** (YAML at the very top) is not a chapter. It is saved verbatim
  to `.talcum/import/front-matter.yml`; a `title:` field becomes the project
  title, else the file name without `.md`.
- **Provenance.** `.talcum/import/source.json` records the source path, size,
  content hash and import time, for traceability and a possible re-import later.
- **Nothing lost, checked before writing.** The preview verifies that every
  word of the source is accounted for (scene text + removed titles + front
  matter) and refuses to import on a mismatch.
- **Target folder** must be new or empty (never mixes into an existing folder or
  project). Scene files and dictionary/history files are written first and
  `talcum.json` last, so an interrupted import never looks like a valid project.
- **Obsidian syntax** (`[[links]]`, `![[embeds]]`, callouts, `%%comments%%`,
  `==highlights==`) is kept verbatim. Embedded attachments are not copied; the
  preview warns how many embeds were found.
- **Line endings** are kept on import; the editor saves `\n` from then on.
- **Commands.** `preview_import(source)` → project title, chapters (title, word
  count, first line), source word count, warnings. `import_markdown(source,
  target, title)` re-parses the source itself (never trusts chunks from the
  frontend) and returns the new project root.
- **UI.** "Import markdown file…" on the welcome screen and via `Ctrl+Shift+O`:
  pick the `.md` file → preview dialog (editable project title, chapter list
  with word counts, totals, warnings) → choose a new/empty destination folder →
  import and open the project.
- **Tests** (fixtures in temp dirs): front matter; setext heading vs separator;
  `---` in fenced code; `***` kept in text; leading/trailing/consecutive
  separators; no separators; CRLF; empty file; titled vs untitled chapters;
  byte-for-byte accounting of the source; non-empty target refused; source
  file hash unchanged after import.

### Phase 2 — Safety & history ✅

- [x] Scene snapshots (manual + automatic before big edits), compare & restore
- [x] Trash browser with restore
- [x] Optional automatic backup to a folder, on an interval and on open/close (git commits deferred)

Snapshots (done):

- **Storage.** `.talcum/snapshots/<scene-stem>/<id>.md` holds the scene text
  byte for byte (`id` is the creation time in unix ms, `-n` suffixed on a
  clash). `index.json` beside them records `{ id, created, kind, label, words }`
  per snapshot. Snapshot files are plain markdown, usable without Talcum; a
  file missing from the index still lists (as manual, so it is never pruned).
- **Kinds.** `manual` (`Ctrl+Alt+S` or the history dialog, optional label);
  automatic: `session` (the text before the first edit of a scene after opening
  the project), `deletion` (before one edit removes ≥ 50 words, or ≥ 20% of a
  scene of ≥ 10 removed words — a big cut or a paste over a selection),
  `restore` (before restoring a snapshot), `external` (before loading a version
  changed on disk over the editor's text).
- **Deduplication.** An automatic snapshot identical to the scene's newest
  snapshot is skipped.
- **Retention.** The 30 newest automatic snapshots per scene are kept; older
  ones move to `.trash/` (never deleted). Manual snapshots are never pruned;
  deleting one moves it to `.trash/`.
- **Snapshots dialog** (`Ctrl+Alt+H`, or "snapshots" in the status bar):
  snapshot list (time, kind, label, words) beside a side-by-side
  `@codemirror/merge` view of the snapshot against the current text, with
  word-level highlighting and per-change revert arrows. "Restore snapshot"
  replaces the whole scene; "Apply" keeps the per-change reverts. Both take a
  `restore` snapshot first and are a single undoable edit in the editor; they
  don't count towards writing history.
- **Commands.** `take_snapshot(root, file, content, kind, label)` →
  the new snapshot or null if deduplicated; `list_snapshots(root, file)` newest
  first; `read_snapshot(root, file, id)`; `trash_snapshot(root, file, id)`.
  Ids and scene files are validated (no path escapes).
- **Tests:** create/list/read; dedup of automatic but not manual; pruning
  beyond the limit moves files to `.trash/` and spares manual ones; files
  missing from the index; invalid ids rejected.

Trash browser (done):

- **What's in `.trash/`.** Trashed scenes (`<stamp>-<scene>.md`), versions
  set aside when resolving a conflict (`<stamp>-<stem>.disk.md` /
  `.mine.md`), and pruned or deleted snapshots
  (`<stamp>-<stem>.snapshot-<id>.md`). Other files are listed as-is.
- **Scene origin.** Trashing a scene now writes a sidecar
  `<trash name>.json` first (the scene's manifest entry with its metadata,
  plus chapter id/title and positions), then moves the file. Scenes trashed
  before this have no sidecar and restore as "Restored scene".
- **Restore** moves the file back into `scenes/` (never copies-and-deletes):
  - a trashed scene keeps its original file name when free, so its snapshots
    reconnect; it returns to its chapter at its old position, or the chapter
    is recreated (same id and title) if it was deleted too;
  - a conflict version or snapshot becomes a new scene right after the scene
    it came from ("Title (disk version)", "Title (snapshot)"), or at the end
    of the manuscript if that scene is gone.
- **No permanent deletion in Talcum** (principle 1); the folder can be
  emptied by hand. The dialog shows the trash's location and size.
- **UI.** "Trash…" in the project menu opens a dialog: items newest
  first (kind, title, when trashed, words) and a read-only preview of the
  selected one, with Restore.
- **Commands.** `trash_scene(root, file, origin)`; `list_trash(root)`;
  `read_trash(root, name)`; `restore_trash(root, name)` → the restored scene
  entry plus its origin, which the frontend places in the manifest. Names
  are validated to stay inside `.trash/`.
- **Tests:** sidecar written and round-tripped; listing classifies each kind
  and skips sidecars/temp files; restore keeps the original name or picks a
  new one on a clash; invalid names rejected.

Backups (done):

- **Off until a folder is chosen** (project menu → Backups…). Folder and
  interval are stored per project in `talcum.json`.
- **Layout.** `<folder>/<project> backups/YYYY-MM-DD_HHMMSS/` (local time),
  each a complete project: manifest, `scenes/`, `.talcum/`, `.trash/`. Other
  files in the project folder are not copied. `talcum-backups.json` records
  the path of the project the backups belong to, so projects with the same
  name stay apart.
- **When.** After opening, every 10/30/60 minutes (or not at all), and on
  closing or switching projects and quitting; skipped if every file matches
  the newest backup. Quitting waits at most 15 s for it.
- **Never half-written.** Copied to `.tmp-…`, flushed, then renamed.
- **Missing folder** (e.g. an unplugged drive) is an error and is never
  created; failures show in the status bar and the dialog.
- **Thinning.** Kept: the 20 newest, the last of each of the 30 latest days
  with backups, and the last of every month.
- **Restore** (in place) puts title, chapters and scenes back as they were.
  The current state is backed up first (no restore if that fails), replaced
  scene text also gets a `restore` snapshot, and scenes added since move to
  `.trash/`. Settings, goals, writing history, dictionary, snapshots and trash
  stay as they are now.
- **Open a copy** restores into a new or empty folder and opens it; the
  current project is untouched. Backups can't be opened in place (edits would
  be lost to thinning): opening one offers to restore it, which also works
  when the original project is gone.
- **Commands.** `back_up_project(root, folder, name)` → false if unchanged;
  `list_backups(root, folder)`; `restore_backup(source, target)`;
  `restore_in_place(root, folder, backup, name)`.
- **Tests:** unchanged skipped; restore round trip; restore in
  place and undoing it; opening a backup refused;
  same-named projects; missing/nested folder; thinning policy; pruning
  touches only backups; crash leftovers.

### Phase 3 — Navigation & research ✅

- [x] Project-wide search & replace
- [x] Corkboard / outline view of synopses
- [x] Notes section (characters, places, research) separate from manuscript
- [x] `[[wiki-links]]` between notes and scenes, backlinks

Search & replace (done):

- **Panel** (`Ctrl+Alt+F`, or the rail) in the binder's place: results
  by scene in manuscript order, headed "Ch 2 / Sc 3" (own titles are shown as
  they are); clicking one opens the scene with the match selected. Searches as you type and again whenever something is saved.
- **Matching.** Literal text on one line, over scene text only (not titles or
  synopses), with "match case" and "whole word". Straight quotes also find
  curly ones (`don't` finds `don’t`), unless the query is only punctuation.
  At most 1000 matches are listed; all are counted and replaced.
- **Replace** all (after confirming) or one scene's matches. Each scene gets a
  `replace` snapshot first. Scenes that fail are reported, the rest proceed.
- **Undo replace** covers the last replace while the project is open. A scene
  edited since is left alone and reported; its snapshot is still there.
- Replaced words don't count towards writing history.
- **Commands.** `search_project(root, query)`; `replace_in_scenes(root, query,
  replacement, files)`; `undo_replace(root, query, replacement, scenes)`.
- **Tests:** case, whole word, Unicode and quotes; positions with CRLF and
  emoji; order and cap; literal replacement; snapshots; undo; failures.

Corkboard & outline (done):

- **One planner, two layouts** (`Ctrl+Alt+B` cards, `Ctrl+Alt+O` rows, or the
  rail), grouped by chapter in manuscript order. It covers the editor,
  which stays mounted, so undo history survives and the same shortcut returns.
- **On each scene:** synopsis and status (editable in place), title
  (double-click to rename), POV, tags and words. Edits go to the same manifest
  fields as the details panel.
- **Selecting** a card makes its scene the active one (details and snapshots
  apply to it) without leaving; "Open", or a click in the binder, opens it in
  the editor.
- **Dragging** a scene by its heading moves it within or between chapters.
  Chapters are moved, and scenes deleted, in the binder.
- The view isn't remembered: a project always opens in the editor.

Notes (done):

- **Notes view** (`Ctrl+Alt+N`, or the rail): the list takes the binder's place and the open note the editor's. The
  open note and undo history are kept while switching to the manuscript and back.
- **Folders.** Characters, Places and Research are always offered; other
  folders in `notes/`, nested ones too, are listed as found. Hidden folders
  (`.obsidian`) and files other than markdown are ignored, but backed up.
- **Titles are file names,** so they can't contain `/ \ : * ? " < > | # ^ [ ]`
  and must be unique in their folder, ignoring case. Renaming or moving never
  replaces a file.
- **Safety as for scenes:** autosave, atomic writes, refusal to overwrite
  outside changes (the version not kept goes to the trash), trash with restore
  to the original folder, and backups. A note moved or deleted by another
  program while open is closed, unless it has unsaved edits.
- Words in notes don't count towards the manuscript, goals or writing history.
- **Commands.** `list_notes(root)`; `new_note(root, folder)`;
  `rename_note(root, file, folder, title)`; `trash_note(root, file)`;
  `stash_note(root, file, content)`; `restore_note(root, name)`; text goes
  through `read_scene` / `write_scene`.
- **Tests:** paths escaping `notes/`; listing; naming, clashes and case-only
  renames; outside edits noticed across a rename; trash round trip; backups.

Wiki-links (done):

- **Syntax** as in Obsidian: `[[Title]]`, `[[Title|text]]`, `[[Title#heading]]`
  (opens the note, not the heading). A target is the title of a note or, if no
  note has it, a scene, ignoring case. `[[Characters/Mara]]` or
  `[[Chapter 2/Scene 1]]` tells equal titles apart; otherwise the first wins.
- **Editor.** `[[` completes titles, adding the folder or chapter only when
  needed. `Ctrl+click` or `Ctrl+Enter` opens a link; if nothing has that title
  it offers to create a note. Live preview shows just the text off the cursor line.
- **Backlinks.** "Linked from" under a note and in the scene details lists each
  link with its context; clicking one opens it there.
- **Renames.** After renaming or moving a note, scene or chapter, links that
  would break or point elsewhere are rewritten. Scenes get a `links` snapshot
  first and still show the same text; files that fail are reported.
- **Commands.** `list_links(root)`; `rewrite_links(root, changes, files)`. What
  a link refers to is decided only in the frontend (`links.ts`).
- **Tests:** rewriting targets, headings and text; renaming back; listing over
  scenes and notes; snapshots; CRLF.

### Phase 4 — Output ✅

- [x] Compile manuscript: choose chapters/scenes, separators, front matter
- [x] Export via Pandoc: DOCX (standard manuscript format), EPUB, PDF, single markdown
- [x] Import: existing markdown folder, or a single file split on headings (beyond the Phase 1.5 `---` importer)

Export (done):

- **Dialog** (`Ctrl+Shift+E`, or the project menu): format, contents and layout
  on one page. Options are kept in the manifest; left-out chapters and scenes
  are stored by id, so new ones are included.
- **Scenes are only read.** `[[Links]]` become their text. `%%comments%%`, HTML
  comments, `![[embeds]]` and web images are left out, and counted in the
  result. A scene file that can't be read stops the export.
- **DOCX and PDF** use standard manuscript format: 12 pt Times, double spaced,
  1 inch margins, "Surname / TITLE / page" header, new page per chapter, and a
  title page with contact details.
- **Between scenes:** `#`, `* * *`, a blank line, or scene titles. Breaks typed
  in a scene (`***`) look the same, except in markdown, where they are kept.
  Empty scenes are skipped; empty chapters keep their heading (dividers).
- **Single line breaks** are kept by default, as the editor shows them; they
  can become paragraphs, or be joined as markdown does.
- **Writing the file** is atomic, after a successful conversion, and refused
  inside the project's own folders. Temporary files are private and removed.
- **Commands.** `export_project(root, options, target)`; `export_tools()`.
- **Tests:** links, comments, code; line breaks; selection; clashing footnotes;
  missing scenes; refused targets; DOCX/EPUB contents (if Pandoc is installed);
  importing an exported file again.

Import (done, extending Phase 1.5):

- **A file** splits at `---` or at headings of a chosen level; higher headings
  become dividers. The likelier way is preselected. Scenes can start at breaks
  (`***`, `---`, a lone `#`) or at headings one level down.
- **A folder:** each file is a chapter, each subfolder a chapter with its files
  as scenes, in natural name order ("Chapter 10" after "Chapter 9"). Titles come
  from a leading heading, front matter or the file name without its sorting
  number. Hidden files and symlinks are ignored, other files counted.
- The word check, untouched source and empty target apply as before.

### AI review

- [x] Review of the open scene in a side panel, with endpoint settings
- [ ] Continuity of a scene against earlier ones: send their text if it fits the
  context. First test how well models find contradictions over a long context
- [ ] Review of the whole book, rechecking each finding against the passages it
  quotes. Per-scene fact summaries only if a single pass misses too much

Scene review (done):

- **Review tab** (`Ctrl+Alt+R`) beside the scene details. One review runs at a
  time, in the background; findings appear as they arrive.
- **Sent:** the scene's text, title, POV and synopsis, to the address shown.
  Redirects are not followed.
- **Findings** are grouped by category (models rate severity inconsistently).
  Quotes that aren't in the scene are flagged; passages edited since are dimmed.
- **Kept:** the latest review per scene, and dismissals, which also hide the same
  finding in later reviews.
- **Quick or thorough:** quick sends `reasoning_effort: low`. If a server rejects
  a request, it is retried without the optional parameters.
- **Room for the reply:** 16k tokens, or half of a smaller context. A scene that
  doesn't fit is refused, never cut.
- **Commands.** `ai_config()`; `save_ai_config(url, model, context_length, key)`;
  `test_ai(url, key)`; `review_scene(id, request, on_progress)`;
  `cancel_review(id)`; `read_reviews(root)`; `save_reviews(root, reviews)`.
- **Tests:** addresses; scenes that don't fit; partial and untidy replies; cut
  streams; retry; redirects and errors; unreadable reviews file.

### UI refinement

- [x] Binder as a collapsible tree (book, chapters, scenes), with row menus,
  keyboard navigation and draft progress
- [x] Activity rail on the left edge, for switching views
- [x] Scene heading on the page
- [x] Scene details in sections, with the characters and places linked from the scene
- [x] Draft progress by status
- [x] Writing modes and save state in the status bar
- [x] Writing statistics
- [x] Sketches: scenes without a place in the book yet
- [x] Tabs for scenes, sketches and notes
- [ ] Split view

All but the first take what fits from `docs/mockup_main.png`. Left out: a menu
bar, storylines, the breadcrumb, and the mockup's colours and monospace labels.

Activity rail (done):

- **Top:** manuscript, corkboard, outline, notes, statistics, and search, which opens beside
  any view. **Bottom:** project menu (moved from the binder, where search and
  notes hid it), shortcuts, settings.
- **Manuscript** returns to the editor and binder, closing search.
- **`Ctrl+\`** hides it along with the binder.
- **Status bar** keeps counts, save state and what concerns the open scene
  (details, review, snapshots).

Scene heading (done):

- **Above the text:** chapter and place in it, title, POV and word count, scrolling
  away with the text. A setting ("Scene heading"), on by default.
- **Clicking the title** renames the scene, through `keepLinks`.
- **"+ New scene"** below the text adds one right after the open scene. Adding a
  scene goes through `keepLinks` too, as its title may already be in use.
- **Never part of the text:** both are CodeMirror block widgets (`pageParts.ts`)
  around elements that Svelte renders.
- **Typewriter mode** now centres the first and last lines as well; its padding
  had been overridden by the editor's own.

Scene details in sections (done):

- **Sections:** title with status, synopsis, point of view, tags, characters,
  places and "Linked from". The status is a chip in the binder's colours.
- **Characters** and **Places** list the notes in those folders (and folders
  inside them) that the scene links to, in order of appearance; clicking one
  opens it. Only `[[links]]` count, so there is no new manifest field.
- **Point of view:** "Open note" appears if a character note has that title.
- The lists follow the saved text, so a new link shows up after the autosave.

Draft progress by status (done):

- **Progress bar** divided into final, revised and draft words, in the binder's
  status colours; the counts are in its tooltip.
- **Chapter markers** take the status of the chapter's least finished scene.
- **Scenes with no text** are in italics.

Status bar (done):

- **Typewriter and focus** are toggles there, as well as shortcuts.
- **Save state** in words: "Saved", "Saving…" (from the first unsaved change) or
  "Not saved". It covers scenes, notes and the manifest. The tooltip has the
  time of the last save and the state of backups, or the error.
- After a failed manifest save, `Ctrl+S` tries again.

Writing statistics (done):

- **A view in the rail** (`Ctrl+Alt+W`), over the editor with the binder beside it.
- **Words per day** for the last 30 days, with the daily goal as a line. Days on
  which more was deleted than written go below zero.
- **Figures:** daily average, best day, days written and daily goal streak.
- **Estimated finish** for the project goal, at the average of the last 30 days, or
  since the first recorded day if later. Needs a week of history.
- **Words by status and by chapter**, from the current text.
- From `.talcum/history.json`, so only words typed in Talcum.

Sketches (done):

- **What they are:** scenes, with details, snapshots and reviews, but no chapter.
  Notes are about the book; a sketch may end up in it.
- **In the binder**, a "Sketches" section below the book: one flat list in any order,
  with the number of sketches.
- **New sketch:** `Ctrl+Alt+K` from any view, or the binder's menus. Titled "Sketch 1" on.
- **Into the book:** drag it into a chapter, "Move to chapter…" in its menu or below its
  text, or "Pull from sketches" below a scene, which puts it right after that one.
- **Out of the book:** "Move to sketches" in a scene's menu, or drag it there.
- **Included in** search and replace, links, backups, the trash, and today's and session
  words. **Not in** the book's total, draft progress, statistics by status and chapter,
  export, corkboard or outline.
- **Links** can name them in full: `[[Sketches/Sketch 1]]`. Moves go through `keepLinks`.

Tabs (done):

- **One strip** above the text for scenes, sketches and notes. Selecting a note's tab
  shows the notes view, with its list in the binder's place. Hidden with the binder
  (`Ctrl+\`), and while the corkboard, outline or statistics cover the text.
- **Temporary tab** (title in italics): whatever is opened goes there, in place of the
  last one. Typing in it or double-clicking it keeps it; `Ctrl`+click, middle-click or
  "Open in new tab" in the binder opens a permanent one, as does `Ctrl`+click or
  middle-click in the notes list.
- **Closing** (`Ctrl+W`) goes to the next tab, else the one before. Undo history is kept
  until the project is closed. When a scene or note is deleted, its tab closes, and only
  a tab of the same kind takes its place, so the view doesn't change.
- **Scroll position** is kept per scene and note, along with the cursor.
- **Reopening a project** brings the tabs back, from `localStorage`.

### Miscellaneous

- [x] Renumber chapters: "Chapter 1" "Chapter 3" "Chapter 2" -> "Chapter 1"
  "Chapter 2" "Chapter 3". Renames them to match their position; the order stays.

Renumbering (done):

- **"Renumber chapters"** in the book row's menu; greyed out if nothing would change.
- **Only "Chapter N" titles** change, counted from 1. A title after the number
  ("Chapter 3: The Storm") and leading zeros are kept.
- **Other chapters** (a prologue, "Chapter One") keep their titles and aren't counted.
- Goes through `keepLinks`, so `[[Chapter 3/Scene 1]]` follows its scene.

### Phase 5 — Distribution

- [x] App icon and branding
- [x] AppImage, deb and rpm packages
- [x] CI builds (GitHub Actions) for Linux
- [x] Desktop integration for KDE and GNOME
- [x] macOS build
- [x] Windows build
- [ ] Signing for Windows, so SmartScreen doesn't warn about the installer
- [ ] Signing for macOS (Apple Developer Program), so it opens without a detour
- [ ] Flatpak (Flathub): the manifest and submission have to be written by hand

Distribution (done):

- **Icon:** a page turning to powder, `src-tauri/icons/icon.svg`. The other sizes are
  made from it with `npx tauri icon src-tauri/icons/icon.svg -o src-tauri/icons` (delete
  the `android` and `ios` folders it adds); `static/favicon.png` is the 128 px one.
- **App identifier** `io.github.arctius1024.talcum-edit`, matching the repository as
  Flathub requires. Settings, tabs and folds kept under the old one (`dev.talcum.app`)
  are moved at the first start.
- **License:** GPL-3.0-or-later.
- **Packages** are built on Ubuntu 24.04, so they need glibc 2.39 or newer. Deb and rpm
  recommend Pandoc and LibreOffice for exporting.
- **AppImage:** built by `scripts/build-appimage.sh`, which adds Enchant's Hunspell
  plugin; spellchecking uses the dictionaries installed on the system. Pandoc and
  LibreOffice run without the AppImage's environment, or they would load its libraries.
- **CI** checks every push to `main` and pull request.

Desktop integration (done; KDE and GNOME are the ones supported):

- **One ID** for the window, menu entry, icon and metadata: the app identifier
  (`desktop::name_windows`). Desktops match a window to its entry by it, and take the icon and
  name from there. Tauri always names its own entry `Talcum.desktop`, so the packages
  hide that one and add ours (`src-tauri/linux/`).
- **One instance:** starting Talcum again raises its window, over D-Bus
  (`<identifier>.Instance`). The launcher's activation token is passed along, without
  which Wayland doesn't let the window take the focus.
- **Projects open from outside:** `talcum.json` is its own file type, and
  `talcum <project folder>` works too. Only existing projects are accepted, and the open
  one is saved first. Other markdown files aren't associated, as they'd be imported.
- **File dialogs** are the desktop's, through the portal (`GTK_USE_PORTAL`; set it to 0
  for GTK's). Questions and messages stay GTK's: the portal has none, and the
  alternative needs `zenity`.
- **AppImage:** "Add to applications menu" in the project menu and on the welcome screen
  writes the entry, icon and file type to `~/.local/share`, and removes them again. After
  moving or replacing the AppImage under another name, add it again.
- **Development builds** use the identifier with `.dev` added, so they run beside an
  installed Talcum, with their own settings and tabs. They have no menu entry, so
  Wayland shows a generic icon.

macOS (done; tested on macOS 27, needs 13.3 or later):

- **One app** for Intel and Apple silicon, built and tried out by the Release workflow
  (`scripts/smoke-test-macos.sh`: types, quits at once, checks that the text was saved).
- **Not signed by Apple,** only ad hoc, so macOS blocks it until it is allowed in
  System Settings.
- **Quit** in the menu bar (`menu.rs`) closes the window, which saves; the predefined
  item ends the app at once. The Dock's Quit still does, so Talcum also saves whenever
  its window loses focus.
- **Shortcuts** use Cmd, and Ctrl keeps its cursor keys (`platform.ts`). Snapshots are
  on ⌥⌘Y, as ⌥⌘H hides other apps.
- **Spelling** is checked by macOS, without a language or dictionary per project.
- `talcum.json` doesn't open from the Finder: file types go by extension there.

Windows (done; tried by hand on one laptop, meant for Windows 10 and 11):

- **Installer** (NSIS) for the current user, without administrator rights. It fetches
  Microsoft's WebView2 if the system lacks it. The Release workflow installs it and tries
  it out (`scripts/smoke-test-windows.ps1`: types, opens a second project, closes, checks
  that the text was saved, uninstalls).
- **Not signed,** so SmartScreen warns about it.
- **One instance,** as on Linux, through Tauri's single-instance plugin.
- **Files in use:** Windows refuses to replace a file another program has open, such as a
  virus scanner or OneDrive, so `rename` in `lib.rs` tries again for about half a second.
- **Paths:** `fs::canonicalize` gives the form `\\?\C:\…`. Resolved paths are compared in
  it, but shown, stored and passed on without it (`plain_path`).
- **Names:** note titles can't be ones Windows reserves (`CON`, `NUL`, `COM1`, …), on any
  system, so that projects can move between them.
- **AltGr** is not taken for Ctrl+Alt, as it types letters on many keyboards.
- **Spelling** is checked by WebView2, without a language or dictionary per project.
- `talcum.json` doesn't open from Explorer: file types go by extension there.
- The backend can be checked from Linux with the `x86_64-pc-windows-gnu` target and Wine
  (with a UTF-8 locale); releases are built with Microsoft's tools.

Releasing:

1. Set the version in `package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`
   and `src-tauri/Cargo.toml` (then `cargo check`, for `Cargo.lock`).
2. Commit, then tag it `v<version>` and push the tag. The tag must match those files.
3. The Release workflow puts the packages in a draft release; try them, then publish it.

Flathub (open): its rules (December 2026) don't allow AI-generated or AI-assisted
manifests, or submissions opened or written with AI tools, and generated code in the
app must be disclosed. The identifier and AppStream metadata (`src-tauri/linux/`) are
ready; the metadata still needs screenshots and a release entry. In the sandbox, Pandoc
and LibreOffice on the system aren't reachable, so export needs a solution first.

## Audit fixes

From an audit of the whole repo on 2026-12-27. Findings 1–5 come from reading the code.

Must fix:

- [x] 1. Closing the window or project, or opening another, went on after a failed save.
  Talcum now asks first.
- [x] 2. Unsaved scene text was kept in one variable, so typing in another scene forgot a scene
  that failed to save. It is kept per file now, saved one at a time (`saves.ts`).
- [x] 3. Returning to a scene showed the editor's cached text but recorded the file on disk as
  seen, so an outside change the watcher missed was overwritten. `Editor.load` now shows
  the text from disk, as an undoable change.
- [x] 4. A failed manifest save passed the checks before restoring, exporting and opening
  a requested project. It is now tried again, and stops them if it still fails.
- [x] 5. Typing was possible while a backup was restored in place, which put old text back.
  The window is locked meanwhile, and `loadProject` leaves the old scene at once.
- [x] 6. Restoring a snapshot with CRLF line endings threw if the cursor was near the end.

Found when reviewing those fixes:

- [x] Text typed in one file while another was being saved could be replaced by the older text.
- [x] Closing didn't wait for text typed, or a manifest save under way, while it was saving.
- [x] Text typed while another project was loading could be dropped. The window is locked
  meanwhile, as for a restore.
- [x] The window could be closed in the middle of a restore. Talcum asks first.

Should fix:

- [x] 7. Scenes and notes had separate copies of the save queue and conflict handling. They share
  `saves.ts`.
- [x] 8. No frontend tests. `npm test` runs in CI and covers the save queue, `relink`,
  `countWords` (with the same cases as in Rust) and `renumbered`.
- [x] 9. Failed actions (opening, adding, deleting scenes) showed nothing, and a chapter could be
  left half trashed. Unhandled errors get a message, and each scene leaves the manifest as it
  is moved.
- [x] 10. The manifest's `version` was never checked. Projects from a newer Talcum are refused.

Nice to have:

- [x] 11. `addChapter` didn't go through `keepLinks`. (`restoreFromTrash` doesn't on purpose:
  trashing leaves links alone, so they find what is restored again.)
- [x] 12. `open_project` and `list_trash` read many files on the main thread.
- [x] 13. The `staticlib` and `cdylib` crate types, which only mobile apps need, were built too.

## Known limitations / tech debt

- Editor keeps an `EditorState` per opened scene for undo history; unbounded
  for a session (fine for hundreds of scenes, revisit if memory grows).
- External edits to `talcum.json` are not detected (Talcum's next manifest
  save wins). Scene files are watched.
- Scene conflicts are resolved by keeping one version (the other goes to
  `.trash/`), not by merging line by line.
- Notes have no snapshots, and project search covers scenes only.
- Restoring a backup in place leaves notes as they are; "Open a copy" has the
  old ones.
- Notes renamed outside Talcum don't have their links updated. Links in code
  aren't highlighted, but are listed and rewritten.
- Word counts include link markup: `[[Mara Berg|Mara]]` counts as two words.
- The AppImage picks a light or dark GTK theme when it starts, so the "System" theme
  may not follow a change until the next start (not tested).
- Exported EPUBs have no cover image. Word files were checked in LibreOffice,
  not in Word itself.
- In exported markdown, reference-style links with the same label in different
  scenes clash (footnotes are renumbered).
- Splitting an imported file separates footnotes collected at its end from the
  scenes that refer to them.
- Folder import treats every markdown file as manuscript, notes included.
- A review finding whose quote occurs more than once in the scene leads to the
  first occurrence. Token counts are estimated from the text's length.
- Manifest is rewritten in full on every binder change.
- AI review has not been tried on macOS or Windows (keys are kept in the keychain and
  the Credential Manager).
- Per-project dictionaries and the language picker are Linux-only (Enchant).
  The picker lists Hunspell dictionaries only (not aspell/nuspell).
- Focus mode's sentence detection is punctuation-based, so abbreviations
  ("Mr.", "e.g.") end a sentence early.
- Live preview covers ATX headings, emphasis/strong/strikethrough, inline
  code, blockquotes, horizontal rules and inline links. Images, tables,
  reference links, setext headings and fenced code still show raw syntax.
- Restoring from the trash moves the file into `scenes/` before the manifest
  is saved; if that save fails the scene file exists but isn't in the binder.
- `external` snapshots are only taken for the open scene (Talcum doesn't
  hold the previous text of other scenes changed on disk).
- Restoring a snapshot doesn't count towards writing history, but undoing a
  restore does (it looks like ordinary editing).
- Backups are full copies, not deduplicated, so each includes all snapshots and
  trash. The backup folder is stored as an absolute path in the manifest, so it
  must be chosen again on another machine. Moving or renaming the project
  starts a new set of backups; the old set stays but isn't listed or thinned.
- Writing history counts words typed in Talcum (per-edit deltas), not external
  edits; days are keyed by the machine's local date at the time of typing.

## Open questions

- Should Talcum offer "Empty trash" (permanent deletion), perhaps only for
  items older than N days? Today the trash is only emptied by hand.
- App-wide settings: global defaults in the app config dir, with per-project
  overrides? (Settings are per-project only today, so a new project starts
  from the built-in defaults.)
