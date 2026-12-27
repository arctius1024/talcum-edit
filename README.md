# <img src="src-tauri/icons/icon.svg" width="40" alt=""> Talcum

A local-first markdown editor for long-form writing.

Projects are plain folders — one markdown file per scene and note, plus a `talcum.json`
manifest for chapter/scene order — so your manuscript stays readable, diffable,
and yours. Built with Tauri 2, Svelte 5, and CodeMirror 6. Release is linux
only at this time - OSX and Windows versions are available but won't have the
same level of usage testing as the Linux variant.

![Talcum's main window: chapters and scenes on the left, the open scene on the right](docs/talcum_main_screen.png)

See [PROJECT.md](PROJECT.md) for the vision and roadmap.

## Features (so far)

- Binder: the book, its chapters and scenes as a collapsible tree with word counts, scene status and
  progress towards the project goal, divided into draft, revised and final words; rename, reorder (drag, or right-click for a menu), trash, and
  renumber chapters to match their order; a trash browser (project menu → Trash…)
  puts deleted scenes back where they were
- Sketches: loose scenes without a place in the book yet, in their own section of the binder. Drag one into a
  chapter or pull it in after the open scene when it fits, or set a scene aside there instead of deleting it.
  They count towards your daily words, but not towards the book's total, and aren't exported
- Buttons along the left edge for the manuscript, corkboard, outline, notes, statistics and search, with the project menu,
  shortcuts and settings below them
- Tabs for the scenes and notes you are working with, back where you left them when you reopen the project
- Scene title, point of view and word count above the text, if you want them; click the title to rename
- Autosave with atomic writes
- Scene, chapter, project, and session word counts
- Writing statistics: words per day against your daily goal, average and best day, words by status and
  chapter, and an estimated finish date for the project goal
- Typewriter mode and distraction-free (binder, tabs and view buttons hidden) mode
- Scene snapshots: manual (`Ctrl+Alt+S`) and automatic (start of session, before large deletions),
  compared side by side with the current text; restore the whole scene or single passages
- Automatic backups (project menu → Backups…): dated plain copies in a folder you choose, made when
  you open and close the project and while you write; restore one in place or open it as a separate copy
- Project-wide search and replace, with a snapshot of every changed scene and one-click undo
- Corkboard and outline: every scene's synopsis as cards or rows, to edit, drag into order and add to
- Notes for characters, places and research, kept apart from the manuscript as plain files named by title
  (`notes/Characters/Mara.md`)
- `[[Links]]` between notes and scenes, completed as you type and kept working when things are renamed;
  notes and scene details list what links to them, and scene details the characters and places a scene links to
- Export to Word and PDF in standard manuscript format, to EPUB, or to a single markdown file, choosing
  which chapters and scenes to include. Word and EPUB need [Pandoc](https://pandoc.org); PDF needs
  LibreOffice as well
- Import a markdown file, split at `---` or at headings, or a whole folder of files
- Optional AI review of a scene (`Ctrl+Alt+R`): comments on contradictions, point of view and language in a
  side panel, from any server with an OpenAI-compatible API, such as one on your own computer. Off until you set
  it up, sends a scene only when you ask, and never changes your text
- Native spellcheck (WebKitGTK + system hunspell dictionaries on Linux), with a per-project
  dictionary and language (Ctrl+, → Spellcheck language / Project dictionary)

On macOS, use Cmd instead of Ctrl (except for `Ctrl+Tab`) and Option instead of Alt. Scene snapshots are on
`Option+Cmd+Y` there.

| Shortcut | Action |
|---|---|
| `F1` | Show all keyboard shortcuts |
| `Ctrl+O` | Open / create project folder |
| `Ctrl+Shift+O` | Import a markdown manuscript into a new project |
| `Ctrl+Shift+E` | Export the manuscript: Word, PDF, EPUB or markdown |
| `Ctrl+Shift+W` | Close project (back to the welcome screen; the next launch starts there too) |
| `Ctrl+S` | Save now |
| `Ctrl+Alt+S` | Take a snapshot of the scene |
| `Ctrl+Alt+K` | New sketch |
| `Ctrl+Alt+H` | Scene snapshots: compare and restore |
| `Ctrl+Alt+B` | Corkboard: scenes as cards with their synopses |
| `Ctrl+Alt+O` | Outline: scenes as rows with their synopses |
| `Ctrl+Alt+N` | Notes: characters, places and research |
| `Ctrl+Alt+W` | Statistics: words per day, by status and by chapter |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+W` | Close the tab |
| `Ctrl+\` | Toggle binder, tabs and view buttons |
| `Ctrl+Shift+T` | Toggle typewriter mode |
| `Ctrl+Shift+F` | Toggle focus mode (dim all but the current paragraph/sentence) |
| `Ctrl+Alt+I` | Toggle scene details (status, POV, tags, synopsis) |
| `Ctrl+Alt+R` | Toggle the AI review of the scene |
| `Ctrl+Alt+F` | Search and replace in the whole project |
| `Ctrl+,` | Project settings (theme, font, size, line width) |
| `↑` / `↓`, `→` / `←` | In the binder: move between rows, expand or collapse |
| `Enter`, `F2`, `Delete` | In the binder: open, rename, move to the trash |
| `Alt+↑` / `Alt+↓` | In the binder: move the scene or chapter |
| `Ctrl+F` | Find / replace in scene |
| `Ctrl+Enter` / `Ctrl+click` | Open the `[[link]]` |

## Installing

Packages for 64-bit Linux (x86-64), an app for macOS and an installer for Windows are on the
[releases page](https://github.com/arctius1024/talcum-edit/releases). The Linux packages need a distribution from about
2024 or later (glibc 2.39: Ubuntu 24.04, Debian 13, Fedora 40).

- **AppImage**, for any of them: `chmod +x Talcum_*.AppImage`, then run it
- **deb** (Debian, Ubuntu): `sudo apt install ./Talcum_*.deb`
- **rpm** (Fedora): `sudo dnf install ./Talcum-*.rpm`
- **macOS** 13.3 or later, Intel or Apple silicon: open `Talcum_*_universal.dmg` and drag Talcum into
  Applications. It isn't signed by Apple, so macOS blocks it at first: start it once, then choose
  "Open Anyway" under System Settings → Privacy & Security
- **Windows** 10 or 11, 64-bit: run `Talcum_*_x64-setup.exe`. It isn't signed, so SmartScreen may warn about
  it: choose "More info", then "Run anyway". Exporting to Word, EPUB and PDF needs
  [Pandoc](https://pandoc.org/installing.html), and PDF also [LibreOffice](https://www.libreoffice.org/download/)

The deb and rpm add Talcum to the applications menu. With the AppImage, choose "Add to applications menu" on
the welcome screen or in the project menu. A project can then be opened by double-clicking its `talcum.json`
in the file manager, or with `talcum <project folder>`.

On Linux, spellchecking uses the Hunspell dictionaries installed on your system, such as `hunspell-en-us` (Debian,
Ubuntu) or `hunspell-en-US` (Fedora).

## Development

Prerequisites: Rust (stable), Node.js, and the
[Tauri Linux dependencies](https://tauri.app/start/prerequisites/#linux). On Fedora:

```sh
sudo dnf install webkit2gtk4.1-devel libsoup3-devel javascriptcoregtk4.1-devel libappindicator-gtk3-devel
```

```sh
npm install
npm run tauri dev      # run in development
npm run tauri build    # build release bundles
```

Recommended editor setup: VS Code with the Svelte, Tauri, and rust-analyzer extensions.

## License

Talcum is free software under the [GNU General Public License](LICENSE), version 3 or later.
