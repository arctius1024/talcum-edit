import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const SCENE_STATUSES = ["draft", "revised", "final"] as const;
export type SceneStatus = (typeof SCENE_STATUSES)[number];

export interface Scene {
  id: string;
  title: string;
  file: string;
  synopsis: string;
  status: SceneStatus;
  /** Point-of-view character. */
  pov: string;
  tags: string[];
}

/** The user-editable metadata fields of a scene. */
export type SceneMeta = Pick<Scene, "synopsis" | "status" | "pov" | "tags">;

export interface Chapter {
  id: string;
  title: string;
  scenes: Scene[];
}

/** Per-project editor appearance; see `settings.ts` for validation and defaults. */
export interface Settings {
  /** `system`, `light`, `dark` or `sepia` (unknown values fall back to `system`). */
  theme: string;
  /** `serif`, `sans`, `mono`, or a font family name. */
  font: string;
  /** Editor text size in px. */
  fontSize: number;
  /** Maximum line width in em. */
  lineWidth: number;
  /** What focus mode keeps undimmed: `paragraph` or `sentence`. */
  focusUnit: string;
  /** Hide markdown syntax away from the cursor line. */
  livePreview: boolean;
  /** Show the scene's title and details above its text. */
  sceneHeading: boolean;
  /** Spellcheck dictionary (e.g. `en_US`); empty for the system language. */
  language: string;
}

/** Per-project backup configuration. */
export interface BackupConfig {
  /** Folder to back up into; empty when backups are off. */
  folder: string;
  /** Minutes between backups while the project is open; 0 for only when opening and closing it. */
  intervalMinutes: number;
}

/** How to export, kept per project. Unknown values are refused when exporting. */
export interface ExportOptions {
  /** `docx`, `pdf`, `epub` or `markdown`. */
  format: string;
  author: string;
  /** Address lines for the title page (DOCX and PDF). */
  contact: string;
  titlePage: boolean;
  /** Markdown placed before the first chapter. */
  frontMatter: string;
  /** Text shown between scenes; empty for a blank line. */
  sceneBreak: string;
  /** Head scenes with their titles instead of separating them. */
  sceneTitles: boolean;
  /** What a single line break in a paragraph becomes: `break`, `paragraph` or `join`. */
  lineBreaks: string;
  smartQuotes: boolean;
  /** `letter` or `a4` (DOCX and PDF). */
  paper: string;
  /** Ids of the chapters and scenes to leave out. */
  excluded: string[];
}

export interface Manifest {
  version: number;
  title: string;
  wordGoal: number | null;
  dailyGoal: number | null;
  sessionGoal: number | null;
  settings: Settings;
  backup: BackupConfig;
  export: ExportOptions;
  chapters: Chapter[];
  /** Scenes without a place in the book yet; not counted or exported. */
  sketches: Scene[];
}

export interface Project {
  root: string;
  manifest: Manifest;
  wordCounts: Record<string, number>;
}

export interface DayStats {
  /** Net words written that day (negative if more was cut than added). */
  words: number;
}

export interface History {
  version: number;
  /** Keyed by local date, `YYYY-MM-DD`. */
  days: Record<string, DayStats>;
}

export const openProject = (root: string) => invoke<Project>("open_project", { root });

export const saveManifest = (root: string, manifest: Manifest) =>
  invoke<void>("save_manifest", { root, manifest });

/** Reads a scene, or a note by its project path (`notes/…`). */
export const readScene = (root: string, file: string) =>
  invoke<string>("read_scene", { root, file });

/**
 * Saves a scene or note. Rejects with a conflict error (see `isConflict`) if the file
 * changed on disk since Talcum last read or wrote it, unless `force` is set.
 */
export const writeScene = (root: string, file: string, content: string, force = false) =>
  invoke<void>("write_scene", { root, file, content, force });

/** Whether a `writeScene` rejection means the file changed on disk. */
export const isConflict = (e: unknown) => String(e).startsWith("conflict:");

/** Keeps a version of a scene in `.trash/` as `<stamp>-<scene>.<label>.md`. */
export const stashVersion = (root: string, file: string, content: string, label: string) =>
  invoke<void>("stash_version", { root, file, content, label });

export interface SceneChanged {
  root: string;
  /** A scene file name, or a note's project path (`notes/…`). */
  file: string;
  /** Word count of the new contents, or null if the file was deleted. */
  words: number | null;
}

/** Starts watching the project's scene and note files, replacing any previous watch. */
export const watchProject = (root: string) => invoke<void>("watch_project", { root });

/**
 * Calls `handler` when a scene or note file changes outside Talcum. One save can
 * produce several events; the last reflects the final contents.
 */
export const onSceneChanged = (handler: (change: SceneChanged) => void) =>
  listen<SceneChanged>("scene-changed", (e) => handler(e.payload));

export const newScene = (root: string, title: string) =>
  invoke<Scene>("new_scene", { root, title });

export interface Note {
  /** Path in the project, e.g. `notes/Characters/Mara.md`. */
  file: string;
  /** Folder inside `notes/`; empty for notes directly in it. */
  folder: string;
  title: string;
}

export interface Notes {
  /** The default folders, then any others found. */
  folders: string[];
  /** Sorted by title. */
  notes: Note[];
}

export const listNotes = (root: string) => invoke<Notes>("list_notes", { root });

/** Creates an empty note in `folder`, called "Untitled" (numbered if need be) if no title is given. */
export const newNote = (root: string, folder: string, title: string | null = null) =>
  invoke<Note>("new_note", { root, folder, title });

/** Renames a note and/or moves it to another folder; rejects if the title is taken or can't be a file name. */
export const renameNote = (root: string, file: string, folder: string, title: string) =>
  invoke<Note>("rename_note", { root, file, folder, title });

/** Moves a note to `.trash/`. */
export const trashNote = (root: string, file: string) => invoke<void>("trash_note", { root, file });

/** Keeps `content` in `.trash/` as if it were a deleted note `file`. */
export const stashNote = (root: string, file: string, content: string) =>
  invoke<void>("stash_note", { root, file, content });

/** Moves a note from the trash back to its folder; returns its project path. */
export const restoreNote = (root: string, name: string) => invoke<string>("restore_note", { root, name });

export const generateId = () => invoke<string>("generate_id");

/** Where a trashed scene was in the manifest, recorded so it can be put back. */
export interface SceneOrigin {
  scene: Scene;
  chapterId: string;
  chapterTitle: string;
  chapterIndex: number;
  sceneIndex: number;
}

/** Moves a scene file to `.trash/`, recording `origin` beside it. */
export const trashScene = (root: string, file: string, origin: SceneOrigin | null = null) =>
  invoke<void>("trash_scene", { root, file, origin });

/** `scene`: a deleted scene; `version`: set aside resolving a conflict (label `disk`/`mine`); `snapshot`: label is its id; `note`: label is its title. */
export type TrashKind = "scene" | "version" | "snapshot" | "note" | "other";

export interface TrashItem {
  /** File name inside `.trash/`. */
  name: string;
  kind: TrashKind;
  /** When it was trashed, in unix seconds (0 if unknown). */
  trashed: number;
  /** The scene file it came from, if known. */
  sceneFile: string | null;
  label: string;
  words: number;
  /** Start of the first non-blank line. */
  excerpt: string;
  origin: SceneOrigin | null;
  /** For notes: the project path to restore to. */
  note: string | null;
}

export interface Trash {
  /** Absolute path of `.trash/`. */
  path: string;
  bytes: number;
  /** Newest first. */
  items: TrashItem[];
}

export interface Restored {
  /** The manifest entry to insert (titled from its origin, or "Restored scene"). */
  scene: Scene;
  kind: TrashKind;
  sceneFile: string | null;
  label: string;
  origin: SceneOrigin | null;
}

export const listTrash = (root: string) => invoke<Trash>("list_trash", { root });

export const readTrash = (root: string, name: string) => invoke<string>("read_trash", { root, name });

/** Moves a trash item back into `scenes/`; the caller inserts the returned entry into the manifest. */
export const restoreTrash = (root: string, name: string) => invoke<Restored>("restore_trash", { root, name });

export interface Backup {
  /** Folder name: local time as `YYYY-MM-DD_HHMMSS`. */
  name: string;
  path: string;
  /** Words in the manuscript. */
  words: number;
  bytes: number;
}

/** Copies the project into a folder `name` (see `backupName`); false if nothing changed since the newest backup. */
export const backUpProject = (root: string, folder: string, name: string) =>
  invoke<boolean>("back_up_project", { root, folder, name });

/** The project's backups in `folder`, newest first. */
export const listBackups = (root: string, folder: string) => invoke<Backup[]>("list_backups", { root, folder });

/** Copies the backup at path `source` into `target` (new or empty); returns the new project root. */
export const restoreBackup = (source: string, target: string) =>
  invoke<string>("restore_backup", { source, target });

/**
 * Puts the manuscript back as it was in the backup named `backup`, first
 * backing up the current state as `name`. Reload the project afterwards.
 */
export const restoreInPlace = (root: string, folder: string, backup: string, name: string) =>
  invoke<void>("restore_in_place", { root, folder, backup, name });

/** Whether an `openProject` rejection means the folder is a backup, which must be restored elsewhere first. */
export const isBackup = (e: unknown) => String(e).startsWith("backup:");

export const readHistory = (root: string) => invoke<History>("read_history", { root });

export const recordWords = (root: string, date: string, words: number) =>
  invoke<DayStats>("record_words", { root, date, words });

export interface SpellLanguages {
  /** What an empty `language` setting resolves to. */
  system: string;
  /** Installed dictionaries (Linux only; empty elsewhere). */
  available: string[];
  /** Whether projects can have their own language and dictionary; else the system decides. */
  perProject: boolean;
}

export const spellLanguages = () => invoke<SpellLanguages>("spell_languages");

/** Points spellchecking at the project's dictionary and `language` ("" for the system language). */
export const activateSpellcheck = (root: string, language: string) =>
  invoke<void>("activate_spellcheck", { root, language });

export const readDictionary = (root: string) => invoke<string[]>("read_dictionary", { root });

/** Replaces the project dictionary; returns it normalised (sorted, deduped). */
export const writeDictionary = (root: string, words: string[]) =>
  invoke<string[]>("write_dictionary", { root, words });

/** Copies words added via the webview's "Learn Spelling" into the project; returns the new list if any were. */
export const syncLearnedWords = () => invoke<string[] | null>("sync_learned_words");

/** How an imported file is divided. */
export interface ImportSplit {
  /** Level of the headings that start chapters, or 0 to split at `---`. Not used for folders. */
  chapters: number;
  /** Where new scenes start: nowhere, at breaks (`***`), or at headings one level below the chapters'. */
  scenes: "none" | "breaks" | "headings";
}

export interface ChapterPreview {
  title: string;
  scenes: number;
  words: number;
  /** Start of the first line of text. */
  excerpt: string;
  /** A heading-only section (e.g. "## Arc 2"), imported as an empty chapter. */
  divider: boolean;
}

export interface ImportPreview {
  title: string;
  chapters: ChapterPreview[];
  /** How the source was divided: as asked for, or else as detected. */
  split: ImportSplit;
  /** Headings of each level, 1 to 6; all 0 for a folder. */
  headings: number[];
  folder: boolean;
  /** Files in a folder that aren't markdown and are left out. */
  otherFiles: number;
  /** Words in the source; always equal to the words imported. */
  sourceWords: number;
  frontMatter: boolean;
  skippedEmpty: number;
  /** Obsidian `![[embeds]]`, whose attachments are not copied. */
  embeds: number;
}

/** Describes what importing a markdown file or folder would create; writes nothing. Without `split`, detects one. */
export const previewImport = (source: string, split?: ImportSplit) =>
  invoke<ImportPreview>("preview_import", { source, split });

/** Creates a project in `target` (new or empty) from `source`; returns its root. The source is never modified. */
export const importMarkdown = (source: string, target: string, title: string, split: ImportSplit) =>
  invoke<string>("import_markdown", { source, target, title, split });

/** Which of the programs that exporting relies on are installed. */
export interface ExportTools {
  pandoc: boolean;
  libreoffice: boolean;
}

export interface ExportResult {
  /** The file written. */
  path: string;
  words: number;
  /** Comments left out. */
  comments: number;
  /** Embedded files and web images left out. */
  embeds: number;
  warnings: string[];
}

export const exportTools = () => invoke<ExportTools>("export_tools");

/** Compiles the saved manuscript into the file `target`, replacing it. */
export const exportProject = (root: string, options: ExportOptions, target: string) =>
  invoke<ExportResult>("export_project", { root, options, target });

export interface SearchQuery {
  /** Literal text on a single line. */
  text: string;
  matchCase: boolean;
  wholeWord: boolean;
}

export interface SearchMatch {
  /** Line number, from 1. */
  line: number;
  /** Start within the line and length, in UTF-16 units. */
  column: number;
  length: number;
  before: string;
  text: string;
  after: string;
}

export interface SceneMatches {
  file: string;
  /** All matches in the scene; `matches` may list fewer. */
  count: number;
  matches: SearchMatch[];
}

export interface ReplaceResult {
  replaced: {
    file: string;
    count: number;
    /** Word count of the scene's new text. */
    words: number;
    /** Id of the snapshot holding the text from before; empty for notes. */
    snapshot: string;
  }[];
  /** Scenes left alone because of an error: [file, error]. */
  failed: [string, string][];
}

/** Finds text in every scene, in manuscript order. */
export const searchProject = (root: string, query: SearchQuery) =>
  invoke<SceneMatches[]>("search_project", { root, query });

/** Replaces every match in the scenes `files`, snapshotting each one first. */
export const replaceInScenes = (root: string, query: SearchQuery, replacement: string, files: string[]) =>
  invoke<ReplaceResult>("replace_in_scenes", { root, query, replacement, files });

/** Points links with the target `from` at `to`. */
export interface LinkChange {
  from: string;
  to: string;
}

/** Finds every `[[link]]`: scenes in manuscript order, then notes. */
export const listLinks = (root: string) => invoke<SceneMatches[]>("list_links", { root });

/** Rewrites links in `files`, snapshotting scenes first. Links in scenes keep showing the same text. */
export const rewriteLinks = (root: string, changes: LinkChange[], files: string[]) =>
  invoke<ReplaceResult>("rewrite_links", { root, changes, files });

/** Undoes a replace made with the same query and replacement; scenes edited since are left alone. */
export const undoReplace = (
  root: string,
  query: SearchQuery,
  replacement: string,
  scenes: { file: string; snapshot: string }[],
) => invoke<ReplaceResult>("undo_replace", { root, query, replacement, scenes });

/** Why a snapshot was taken: by hand, or automatically before a risky change. */
export type SnapshotKind = "manual" | "session" | "deletion" | "restore" | "external" | "replace" | "links";

export interface Snapshot {
  /** Creation time in unix ms, `-n` suffixed on a clash. */
  id: string;
  /** Creation time in unix ms. */
  created: number;
  kind: SnapshotKind;
  label: string;
  words: number;
}

/** Saves `content` as a snapshot of a scene; null if an automatic one matched the newest snapshot. */
export const takeSnapshot = (root: string, file: string, content: string, kind: SnapshotKind, label = "") =>
  invoke<Snapshot | null>("take_snapshot", { root, file, content, kind, label });

/** A scene's snapshots, newest first. */
export const listSnapshots = (root: string, file: string) => invoke<Snapshot[]>("list_snapshots", { root, file });

export const readSnapshot = (root: string, file: string, id: string) =>
  invoke<string>("read_snapshot", { root, file, id });

/** Moves a snapshot to the project's `.trash/`. */
export const trashSnapshot = (root: string, file: string, id: string) =>
  invoke<void>("trash_snapshot", { root, file, id });

/** The AI endpoint, stored for the app rather than the project. */
export interface AiConfig {
  /** Base address including the version, e.g. `http://localhost:11434/v1`; empty when AI review is off. */
  url: string;
  model: string;
  /** Tokens the model can handle, prompt and reply together. */
  contextLength: number;
  /** Whether an API key is stored in the system keyring. */
  hasKey: boolean;
}

export interface AiConnection {
  /** The address as it will be stored. */
  url: string;
  models: { id: string; contextLength: number | null }[];
}

export const aiConfig = () => invoke<AiConfig>("ai_config");

/** Stores the endpoint; an empty `url` turns AI review off. A null `key` keeps the stored one if `url` is unchanged. */
export const saveAiConfig = (url: string, model: string, contextLength: number, key: string | null) =>
  invoke<AiConfig>("save_ai_config", { url, model, contextLength, key });

/** Lists the models at an address, with the stored key if `key` is null. Sends no text. */
export const testAi = (url: string, key: string | null) => invoke<AiConnection>("test_ai", { url, key });

export interface Finding {
  /** `continuity`, `point-of-view`, `clarity`, `prose`, `grammar` or `other`. */
  category: string;
  /** The passage it is about, as the model quoted it. */
  quote: string;
  /** Another passage it conflicts with. */
  relatedQuote: string | null;
  explanation: string;
  /** Set when a quoted passage wasn't in the text that was reviewed. */
  unverified: boolean;
}

export interface Review {
  /** When it finished, in unix ms. */
  created: number;
  model: string;
  quick: boolean;
  findings: Finding[];
}

export interface Dismissal {
  /** Scene file. */
  file: string;
  category: string;
  quote: string;
  relatedQuote: string | null;
}

/** `.talcum/reviews.json`: the latest review of each scene file, and what was dismissed. */
export interface Reviews {
  version: number;
  scenes: Record<string, Review>;
  dismissed: Dismissal[];
}

export const readReviews = (root: string) => invoke<Reviews>("read_reviews", { root });

export const saveReviews = (root: string, reviews: Reviews) => invoke<void>("save_reviews", { root, reviews });

export interface ReviewRequest {
  text: string;
  title: string;
  pov: string;
  synopsis: string;
  /** Less reasoning: faster, but misses subtler problems. */
  quick: boolean;
}

/**
 * Sends a scene's text to the AI endpoint for review. `onFindings` gets all findings
 * so far as they arrive. Resolves to null if cancelled with `cancelReview(id)`.
 */
export function reviewScene(id: string, request: ReviewRequest, onFindings: (findings: Finding[]) => void) {
  const onProgress = new Channel<{ findings: Finding[] }>();
  onProgress.onmessage = ({ findings }) => onFindings(findings);
  return invoke<Finding[] | null>("review_scene", { id, request, onProgress });
}

export const cancelReview = (id: string) => invoke<void>("cancel_review", { id });

/** The project Talcum was started with or asked to open since, once. */
export const takeRequestedProject = () => invoke<string | null>("take_requested_project");

/** Called when another start of Talcum asks for a project; get it with `takeRequestedProject`. */
export const onOpenProject = (callback: () => void) => listen("open-project", callback);

/** Whether the AppImage is in the applications menu; null if this isn't an AppImage. */
export const menuEntry = () => invoke<boolean | null>("menu_entry");

export const setMenuEntry = (add: boolean) => invoke<void>("set_menu_entry", { add });
