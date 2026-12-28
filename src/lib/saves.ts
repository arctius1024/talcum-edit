/** Saves scenes and notes: what is still unsaved, one save at a time, and conflicts with outside changes. */

import * as api from "./api.ts";
import { isNote } from "./tabs.ts";

export interface SaveState {
  status: "saved" | "pending" | "saving" | "error";
  error: string;
}

/** Text to be saved to a scene's or note's file. */
export interface Unsaved {
  root: string;
  file: string;
  text: string;
}

/** Keeps the version not chosen in a conflict in the project's trash. */
function stash({ root, file }: Unsaved, text: string, which: "disk" | "mine") {
  if (!isNote(file)) return api.stashVersion(root, file, text, which);
  const label = which === "disk" ? "disk version" : "your version";
  return api.stashNote(root, file.replace(/\.md$/, ` (${label}).md`), text);
}

export function saveQueue({
  keepMine,
  onLoad,
  onState,
}: {
  /** Asks which version to keep of a file that changed on disk: the unsaved one, or the one on disk. */
  keepMine: (file: string) => Promise<boolean>;
  /** The version on disk was chosen, over the text `mine`. */
  onLoad: (chosen: Unsaved, mine: string) => Promise<void>;
  onState: (state: SaveState) => void;
}) {
  /** By project and file, so text that can't be saved stays here whatever is written next. */
  const unsaved = new Map<string, Unsaved>();
  const keyOf = (root: string, file: string) => `${root}\n${file}`;
  let saving: Promise<void> = Promise.resolve();

  async function resolveConflict(key: string, p: Unsaved) {
    const keep = await keepMine(p.file);
    // Typing may have continued meanwhile; the newest text is "mine".
    const mine = unsaved.get(key)?.text ?? p.text;
    unsaved.delete(key);
    try {
      const disk = await api.readScene(p.root, p.file);
      await stash(p, keep ? disk : mine, keep ? "disk" : "mine");
      if (keep) await api.writeScene(p.root, p.file, mine, true);
      else await onLoad({ ...p, text: disk }, mine);
    } catch (e) {
      if (!unsaved.has(key)) unsaved.set(key, { ...p, text: mine });
      throw e;
    }
  }

  async function saveAll() {
    if (!unsaved.size) return;
    onState({ status: "saving", error: "" });
    let error = "";
    for (const key of [...unsaved.keys()]) {
      const p = unsaved.get(key); // only now: it may have been typed on while others were saved
      if (!p) continue;
      unsaved.delete(key);
      try {
        await api.writeScene(p.root, p.file, p.text).catch((e) => {
          if (!api.isConflict(e)) throw e;
          return resolveConflict(key, p);
        });
      } catch (e) {
        if (!unsaved.has(key)) unsaved.set(key, p);
        error = String(e);
      }
    }
    onState(error ? { status: "error", error } : { status: unsaved.size ? "pending" : "saved", error: "" });
  }

  return {
    /** Holds new text for a file until the next `flush`. */
    put(root: string, file: string, text: string) {
      unsaved.set(keyOf(root, file), { root, file, text });
      onState({ status: "pending", error: "" });
    },
    /** The unsaved text of a file, if any. */
    text: (root: string, file: string) => unsaved.get(keyOf(root, file))?.text,
    /** Whether nothing is unsaved. */
    isEmpty: () => !unsaved.size,
    /** Saves everything put so far, after any save under way. What fails is kept for the next time. */
    flush: () => (saving = saving.then(saveAll)),
    /** Gives up on what could not be saved. */
    clear() {
      unsaved.clear();
      onState({ status: "saved", error: "" });
    },
  };
}

export type SaveQueue = ReturnType<typeof saveQueue>;
