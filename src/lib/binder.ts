/** Which parts of the binder tree are folded, remembered on this computer, and its word counts. */

import type { Manifest } from "./api.ts";

/** Stands for the book, the root of the tree, among chapter and scene ids. */
export const BOOK = "book";

const foldKey = (root: string) => `talcum.folded:${root}`;

/** Ids folded when the project was last open here; empty if unknown. */
export function loadFolded(root: string): string[] {
  try {
    const ids: unknown = JSON.parse(localStorage.getItem(foldKey(root)) ?? "[]");
    return Array.isArray(ids) ? ids.filter((id) => typeof id === "string") : [];
  } catch {
    return [];
  }
}

/** Remembers the folded ids, leaving out chapters that no longer exist. */
export function saveFolded(root: string, folded: string[], manifest: Manifest) {
  const ids = folded.filter((id) => id === BOOK || manifest.chapters.some((c) => c.id === id));
  try {
    if (ids.length) localStorage.setItem(foldKey(root), JSON.stringify(ids));
    else localStorage.removeItem(foldKey(root));
  } catch (e) {
    console.warn("binder:", e); // only a convenience
  }
}

const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

/** A word count short enough for the tree: `842`, `3.1k`, `96.4k`. */
export const shortCount = (words: number) => compact.format(words).replace("K", "k");

/** "Chapter 3", with or without a title after it: "Chapter 3: The Storm". */
const NUMBERED = /^(\s*chapter\s+)(\d+)(?![\w]|[.,]\d)/i;

/**
 * Chapter titles with "Chapter N" counted from 1 in the order given. Other
 * chapters, such as a prologue, keep their titles and aren't counted.
 */
export function renumbered(titles: string[]): string[] {
  let n = 0;
  return titles.map((title) =>
    title.replace(NUMBERED, (_, chapter: string, old: string) => {
      const number = String(++n);
      return chapter + (old.startsWith("0") ? number.padStart(old.length, "0") : number); // "Chapter 01"
    }),
  );
}
