# CLAUDE.md

Guidance for working in this repo. For vision, decisions, and the roadmap see
[PROJECT.md](PROJECT.md) — read it before starting feature work, and update it
(roadmap checkboxes, decision log, known limitations) when work lands.

## What this is

Talcum: a local-first markdown editor for long-form writing (novels). Tauri 2
(Rust) backend + SvelteKit/Svelte 5 + CodeMirror 6 frontend. Linux is the
primary target (WebKitGTK webview).

## Commands

```sh
npm run tauri dev                      # run the app (Vite dev server + Rust)
npm run check                          # svelte-check / TypeScript — must be 0 errors, 0 warnings
npm test                               # frontend unit tests (tests/, run by Node itself)
npm run build                          # frontend production build
(cd src-tauri && cargo test)           # backend unit tests
(cd src-tauri && cargo clippy)         # lint — keep warning-free
npm run tauri build                    # release bundles
scripts/build-appimage.sh              # the AppImage as released (on Ubuntu 24.04, as CI does)
```

Linux build deps (Fedora): `webkit2gtk4.1-devel libsoup3-devel javascriptcoregtk4.1-devel libappindicator-gtk3-devel`.

Before calling work done: `npm run check`, `npm test`, `cargo test`, `cargo clippy` all clean.
Rust changes require restarting `tauri dev` (frontend hot-reloads, backend doesn't).

## Layout

```text
src-tauri/src/lib.rs        Tauri commands, project format, atomic writes, app setup
src-tauri/src/spell.rs      spellcheck language + per-project dictionary (Enchant redirection, Linux)
src-tauri/src/watch.rs      scene/note file watcher + conflict-checked writes
src-tauri/src/snapshot.rs   scene snapshots in .talcum/snapshots/ (dedup, pruning to .trash/)
src-tauri/src/notes.rs      notes/ folder: listing, titles, path validation, create/rename
src-tauri/src/links.rs      finds [[links]] and rewrites the targets the frontend tells it to
src-tauri/src/trash.rs      .trash/ listing + restore; trashed scenes get a .json origin sidecar
src-tauri/src/backup.rs     dated project copies in a user-chosen folder, thinning, restore in place or to a new folder
src-tauri/src/ai.rs         AI review: endpoint settings (app config + keyring), requests, parsing streamed findings
src-tauri/src/reviews.rs    .talcum/reviews.json: latest review per scene, dismissed findings
src-tauri/src/search.rs     project-wide search/replace (plain scan) + undoing a replace
src-tauri/src/import.rs     markdown importer: a file split at `---` or headings, or a folder; never writes the source
src-tauri/src/export.rs     compiles the manuscript to markdown, DOCX/EPUB (Pandoc) or PDF (DOCX via LibreOffice)
src-tauri/src/docx.rs       manuscript format for Word: reference document, title page, document properties
src-tauri/src/desktop.rs    desktop integration: single instance, projects opened from outside, native dialogs, AppImage menu entry; runs system programs outside the AppImage's environment
src-tauri/src/menu.rs       macOS menu bar; its Quit closes the window so that everything is saved
src-tauri/assets/           Word styles and EPUB stylesheet, compiled in
src-tauri/capabilities/     permission allowlist — add entries when using new plugin/window APIs
src-tauri/tauri.conf.json   window + bundle config (dragDropEnabled=false so HTML5 DnD works)
src-tauri/windows/          manifest linked into the Windows app and its tests
src-tauri/linux/            menu entry, project file type and AppStream metadata, named by the app identifier
scripts/                    AppImage build (adds the spellchecker), trial runs of the macOS and Windows apps, release version check
.github/                    CI (checks) and Release (packages, draft release for v* tags)
src/lib/api.ts              typed wrappers around invoke(); TS mirrors of Rust structs
src/lib/wordcount.ts        word counting (must match Rust count_words)
src/lib/saves.ts            save queue for scenes and notes: unsaved text per file, conflicts with outside changes
src/lib/snapshots.ts        auto-snapshot policy (large deletion threshold), labels, time formatting
src/lib/history.ts          local-date keys; streaks, averages, finish date and chart axis for writing history
src/lib/settings.ts         appearance settings: defaults, validation, applying to the document
src/lib/focusMode.ts        CodeMirror plugin dimming text outside the current paragraph/sentence
src/lib/livePreview.ts      CodeMirror plugin hiding markdown syntax off the cursor line
src/lib/links.ts            what [[links]] refer to, relinking after renames, links from and to a file (LINK regex must match links.rs)
src/lib/wikiLinks.ts        CodeMirror [[link]] highlighting, completion, opening
src/lib/Backlinks.svelte    "Linked from" list, in notes and scene details
src/lib/Editor.svelte       CodeMirror 6 setup; per-scene EditorState cache; load/forget/focus exports
src/lib/pageParts.ts        CodeMirror block widgets showing elements above and below the text
src/lib/SceneHeading.svelte scene title (click to rename), chapter, POV and words, above the text
src/lib/Binder.svelte       book/chapter/scene tree and the sketches; pure UI, all mutations via callback props
src/lib/binder.ts           sketches as a group beside the chapters, which parts of the tree are folded (localStorage, per project), chapter renumbering and status, word counts
src/lib/tabs.ts             open tabs: temporary and permanent, order, neighbours, localStorage per project
src/lib/Tabs.svelte         tab strip above the text; opening and closing done by the page
src/lib/Rail.svelte         icon strip on the left edge: views, search, project menu, shortcuts, settings
src/lib/Menu.svelte         popup menu (binder rows, add, project menu)
src/lib/GoalPopover.svelte  session/daily/project goal editor + recent stats
src/lib/SearchPanel.svelte  project search panel (takes the binder's place); replace/undo done by the page
src/lib/Planner.svelte      corkboard / outline of synopses, shown over the (still mounted) editor
src/lib/Notes.svelte        notes list + own Editor, over the scene editor; stays mounted
src/lib/Statistics.svelte   words per day, averages, finish date, words by status and chapter; over the editor
src/lib/SceneInspector.svelte  right panel: scene status, synopsis, POV, tags, linked characters and places
src/lib/reviews.ts          locating quoted passages, matching dismissals, local-address check
src/lib/ReviewPanel.svelte  right panel: AI review of the scene (requests run in the page)
src/lib/AiDialog.svelte     AI endpoint settings with connection test
src/lib/SettingsDialog.svelte  project settings dialog (live preview)
src/lib/SnapshotDialog.svelte  snapshot list + @codemirror/merge comparison, restore/apply
src/lib/TrashDialog.svelte     trash browser: items, preview, restore (placement done by the page)
src/lib/backups.ts          backup intervals, folder name <-> time, size formatting
src/lib/BackupDialog.svelte    backup folder/interval, backup list, restore a copy
src/lib/ImportDialog.svelte    import preview (how to split, chapters, word check) before choosing a folder
src/lib/export.ts           export formats and choices, which scenes are included
src/lib/ExportDialog.svelte    export options and contents, result of the export
src/lib/platform.ts         macOS differences: Cmd instead of Ctrl, shortcuts written with its symbols
src/lib/shortcuts.ts        every keyboard shortcut (keys, description, matcher); drives the F1 dialog
src/lib/ShortcutsDialog.svelte F1 shortcut reference
src/routes/+page.svelte     app state, autosave, project loading, binder operations, status bar
src/app.css                 theme variables; light default, dark/sepia via :root[data-theme]
```

## Conventions

- **Data safety first.** All file writes go through `write_atomic`. Never delete
  user files — move to `.trash/`. (Sole exception: `backup.rs` thins out old
  backups it made itself.) Validate any frontend-supplied file name with
  `scene_path` (rejects separators, leading dots), or `note_path` for notes,
  which are named by project path (`notes/<folder>/<Title>.md`). Scene and note
  reads/writes go
  through `read_scene_text` / `SceneWatch::write` so external-change
  detection knows what Talcum itself wrote.
- **Filesystem access only in Rust.** The frontend never touches the fs plugin;
  add a Tauri command instead.
- **AI only comments.** Text is sent only when the user asks for a review, only to
  the endpoint in the app's settings (never one from a project), and replies
  never change the manuscript.
- **Keep Rust and TS types in sync.** Rust structs use `#[serde(rename_all = "camelCase")]`;
  update `src/lib/api.ts` alongside. New manifest fields need `#[serde(default)]`
  so older projects still load; bump `version` only for breaking format changes.
- **Word counting** is implemented twice (Rust `count_words`, TS `countWords`)
  and must give identical results: add cases for both to `tests/wordcount.json`.
- **Svelte 5 runes only** (`$state`, `$derived`, `$props`, `$effect`). Use
  `class={[...]}`/object syntax, not deprecated `class:` directives. Pass
  `$state.snapshot(x)` to `invoke`, not proxies.
- **SvelteKit 3:** config lives in `sveltekit({...})` in `vite.config.js` (no
  `svelte.config.js`). Import shared code via `#lib/...` (package.json
  `imports`), not `$lib`, with explicit `.ts` extensions (`#lib/api.ts`).
- **Keyboard shortcuts** are defined only in `src/lib/shortcuts.ts` (the
  page dispatches through `matchShortcut`, the F1 dialog lists the table).
  Add new ones there, and to the README table. Write keys as `Ctrl+…`, through
  `shortcutText` wherever they are shown, and test for them with `modKey`.
- **Sketches** are scenes in `manifest.sketches` instead of a chapter. Anything that
  goes through the project's scenes must choose: all of them (`all_scenes()` in Rust,
  `allScenes` in the page: search, links, backups) or only the book's
  (`chapters`: totals, statistics, export).
- **Opening a scene or note** goes through the page's `openScene` / `showNote`, which give it
  a tab (`arrive`); anything that removes one calls `closeTabs`.
- **Changing titles or their order** (notes, scenes, chapters) goes through the
  page's `keepLinks`, which rewrites the links that would break.
- **Child components don't mutate parent state**; they call callback props.
- **CodeMirror:** never `dispatch` from inside an update listener — use
  `EditorState.transactionExtender` or state fields. Extensions that toggle
  at runtime go in a `Compartment`.
- **Running other programs** (Pandoc, LibreOffice): pass the `Command` through
  `desktop::system_program`, or it loads the AppImage's libraries, and opens a terminal
  window on Windows.
- **Renaming** files goes through `rename` in `lib.rs` (Windows needs retries). Paths from
  `fs::canonicalize` are for comparing; use `plain_path` or `dunce` before showing, storing
  or passing them on.
- **Platform-specific Rust** behind `#[cfg(target_os = "...")]`; keep other
  platforms compiling.
- Match existing comment density: doc comments on commands and non-obvious
  helpers, no narration.
- Add unit tests in `lib.rs`'s `tests` module for backend logic (they use temp dirs).
