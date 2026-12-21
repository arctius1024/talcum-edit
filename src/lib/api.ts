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
