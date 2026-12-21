import { invoke } from "@tauri-apps/api/core";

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
  /** Spellcheck dictionary (e.g. `en_US`); empty for the system language. */
  language: string;
}

export interface Manifest {
  version: number;
  title: string;
  wordGoal: number | null;
  dailyGoal: number | null;
  sessionGoal: number | null;
  settings: Settings;
  chapters: Chapter[];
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

export const readScene = (root: string, file: string) =>
  invoke<string>("read_scene", { root, file });

export const writeScene = (root: string, file: string, content: string) =>
  invoke<void>("write_scene", { root, file, content });

export const newScene = (root: string, title: string) =>
  invoke<Scene>("new_scene", { root, title });

export const generateId = () => invoke<string>("generate_id");

export const trashScene = (root: string, file: string) =>
  invoke<void>("trash_scene", { root, file });

export const readHistory = (root: string) => invoke<History>("read_history", { root });

export const recordWords = (root: string, date: string, words: number) =>
  invoke<DayStats>("record_words", { root, date, words });

export interface SpellLanguages {
  /** What an empty `language` setting resolves to. */
  system: string;
  /** Installed dictionaries (Linux only; empty elsewhere). */
  available: string[];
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
