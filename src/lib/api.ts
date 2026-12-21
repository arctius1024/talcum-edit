import { invoke } from "@tauri-apps/api/core";

export interface Scene {
  id: string;
  title: string;
  file: string;
  synopsis: string;
}

export interface Chapter {
  id: string;
  title: string;
  scenes: Scene[];
}

export interface Manifest {
  version: number;
  title: string;
  wordGoal: number | null;
  dailyGoal: number | null;
  sessionGoal: number | null;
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
