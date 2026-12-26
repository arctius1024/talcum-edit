/** The tabs above the text: scenes, sketches and notes kept at hand, remembered on this computer. */

export interface Tab {
  /** A scene's id, or a note's path in the project. */
  key: string;
  /** Only being looked at: the next thing opened takes its place. At most one tab is. */
  temporary: boolean;
}

/** Whether a file or a tab's key is a note's path; scene ids and files never start like this. */
export const isNote = (key: string) => key.startsWith("notes/");

/**
 * Makes sure `key` has a tab. A temporary one takes the place of the last
 * temporary tab, if any; others go right after the tab `after`, or at the end.
 * An existing tab stays where it is, but stops being temporary if asked to.
 */
export function openTab(tabs: Tab[], key: string, temporary: boolean, after: string | null): Tab[] {
  if (tabs.some((t) => t.key === key)) return temporary ? tabs : keepTab(tabs, key);
  const tab = { key, temporary };
  const old = temporary ? tabs.findIndex((t) => t.temporary) : -1;
  if (old >= 0) return tabs.with(old, tab);
  const at = tabs.findIndex((t) => t.key === after);
  return tabs.toSpliced(at < 0 ? tabs.length : at + 1, 0, tab);
}

/** Makes a tab permanent. */
export function keepTab(tabs: Tab[], key: string): Tab[] {
  if (!tabs.some((t) => t.key === key && t.temporary)) return tabs;
  return tabs.map((t) => (t.key === key ? { key, temporary: false } : t));
}

/** Moves tab `from` to sit before tab `to` (indices before the move; `to` may equal the count). */
export function moveTab(tabs: Tab[], from: number, to: number): Tab[] {
  if (to === from || to === from + 1) return tabs;
  return tabs.toSpliced(from, 1).toSpliced(to > from ? to - 1 : to, 0, tabs[from]);
}

/** The tab to go to when `key` closes along with the rest of `closing`: the next one that fits, else the last before it. */
export function neighbour(
  tabs: Tab[],
  key: string,
  closing: Set<string>,
  fits: (key: string) => boolean = () => true,
): string | null {
  const at = tabs.findIndex((t) => t.key === key);
  const ok = (t: Tab) => !closing.has(t.key) && fits(t.key);
  return (tabs.slice(at + 1).find(ok) ?? tabs.slice(0, Math.max(at, 0)).findLast(ok))?.key ?? null;
}

const tabsKey = (root: string) => `talcum.tabs:${root}`;

/** The tabs open when the project was last used here, and the one in front. */
export function loadTabs(root: string): { tabs: Tab[]; front: string | null } {
  try {
    const saved = JSON.parse(localStorage.getItem(tabsKey(root)) ?? "{}");
    const seen = new Set<string>();
    const tabs: Tab[] = [];
    for (const { key, temporary } of saved.tabs ?? []) {
      if (typeof key !== "string" || seen.has(key)) continue;
      seen.add(key);
      tabs.push({ key, temporary: temporary === true && !tabs.some((t) => t.temporary) });
    }
    return { tabs, front: typeof saved.front === "string" ? saved.front : null };
  } catch {
    return { tabs: [], front: null };
  }
}

export function saveTabs(root: string, tabs: Tab[], front: string | null) {
  try {
    localStorage.setItem(tabsKey(root), JSON.stringify({ tabs, front }));
  } catch (e) {
    console.warn("tabs:", e); // only a convenience
  }
}
