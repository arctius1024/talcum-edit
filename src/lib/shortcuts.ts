/**
 * Every keyboard shortcut, in one place: the page dispatches app shortcuts
 * through `matchShortcut`, and the F1 dialog lists this table. Entries
 * without an `id` are handled by CodeMirror or the binder and listed for reference only.
 */

import { IS_MAC, modKey, shortcutText } from "./platform.ts";

export type ShortcutId =
  | "help"
  | "open"
  | "import"
  | "export"
  | "close"
  | "sketch"
  | "save"
  | "snapshot"
  | "snapshots"
  | "settings"
  | "search"
  | "corkboard"
  | "outline"
  | "notes"
  | "statistics"
  | "binder"
  | "nextTab"
  | "previousTab"
  | "closeTab"
  | "inspector"
  | "review"
  | "typewriter"
  | "focus";

export interface Shortcut {
  id?: ShortcutId;
  keys: string;
  description: string;
  group: "Project" | "View" | "Binder" | "Editor" | "Help";
  matches?: (e: KeyboardEvent) => boolean;
}

/** Ctrl (Cmd on macOS) plus `key`, with exactly the given Shift/Alt state. */
function ctrl(key: string, { shift = false, alt = false, code }: { shift?: boolean; alt?: boolean; code?: string } = {}) {
  return (e: KeyboardEvent) =>
    modKey(e) &&
    e.shiftKey === shift &&
    e.altKey === alt &&
    // Alt changes `key` on some layouts, so physical `code` is accepted too.
    (e.key.toLowerCase() === key || e.code === code);
}

/** Ctrl+Tab on every system: macOS uses Cmd+Tab to switch apps. */
function tab(shift: boolean) {
  // GTK has its own `key` for Shift+Tab.
  return (e: KeyboardEvent) => e.ctrlKey && !e.metaKey && !e.altKey && e.shiftKey === shift && e.code === "Tab";
}

const ALL: Shortcut[] = [
  { id: "help", keys: "F1", description: "Show this list of shortcuts", group: "Help", matches: (e) => e.key === "F1" },
  { keys: "Esc", description: "Close a dialog or popup", group: "Help" },

  { id: "open", keys: "Ctrl+O", description: "Open or create a project folder", group: "Project", matches: ctrl("o") },
  {
    id: "import",
    keys: "Ctrl+Shift+O",
    description: "Import a markdown manuscript into a new project",
    group: "Project",
    matches: ctrl("o", { shift: true }),
  },
  {
    id: "export",
    keys: "Ctrl+Shift+E",
    description: "Export the manuscript: Word, PDF, EPUB or markdown",
    group: "Project",
    matches: ctrl("e", { shift: true }),
  },
  {
    id: "close",
    keys: "Ctrl+Shift+W",
    description: "Close the project and return to the welcome screen",
    group: "Project",
    matches: ctrl("w", { shift: true }),
  },
  {
    id: "sketch",
    keys: "Ctrl+Alt+K",
    description: "New sketch: a scene without a place in the book yet",
    group: "Project",
    matches: ctrl("k", { alt: true, code: "KeyK" }),
  },
  { id: "save", keys: "Ctrl+S", description: "Save now (autosave also runs as you type)", group: "Project", matches: ctrl("s") },
  {
    id: "snapshot",
    keys: "Ctrl+Alt+S",
    description: "Take a snapshot of the scene",
    group: "Project",
    matches: ctrl("s", { alt: true, code: "KeyS" }),
  },
  {
    id: "snapshots",
    keys: IS_MAC ? "Ctrl+Alt+Y" : "Ctrl+Alt+H", // ⌥⌘H hides other apps
    description: "Scene snapshots: compare with the current text and restore",
    group: "Project",
    matches: IS_MAC ? ctrl("y", { alt: true, code: "KeyY" }) : ctrl("h", { alt: true, code: "KeyH" }),
  },
  {
    id: "search",
    keys: "Ctrl+Alt+F",
    description: "Search and replace in the whole project",
    group: "Project",
    matches: ctrl("f", { alt: true, code: "KeyF" }),
  },
  {
    id: "settings",
    keys: "Ctrl+,",
    description: "Project settings: theme, font, spellcheck, dictionary",
    group: "Project",
    matches: ctrl(","),
  },

  {
    id: "corkboard",
    keys: "Ctrl+Alt+B",
    description: "Corkboard: scenes as cards with their synopses",
    group: "View",
    matches: ctrl("b", { alt: true, code: "KeyB" }),
  },
  {
    id: "outline",
    keys: "Ctrl+Alt+O",
    description: "Outline: scenes as rows with their synopses",
    group: "View",
    matches: ctrl("o", { alt: true, code: "KeyO" }),
  },
  {
    id: "notes",
    keys: "Ctrl+Alt+N",
    description: "Notes: characters, places and research",
    group: "View",
    matches: ctrl("n", { alt: true, code: "KeyN" }),
  },
  {
    id: "statistics",
    keys: "Ctrl+Alt+W",
    description: "Statistics: words per day, by status and by chapter",
    group: "View",
    matches: ctrl("w", { alt: true, code: "KeyW" }),
  },
  { id: "binder", keys: "Ctrl+\\", description: "Show or hide the binder, tabs and view buttons", group: "View", matches: ctrl("\\") },
  {
    id: "nextTab",
    keys: "Ctrl+Tab",
    description: "Next tab",
    group: "View",
    matches: tab(false),
  },
  {
    id: "previousTab",
    keys: "Ctrl+Shift+Tab",
    description: "Previous tab",
    group: "View",
    matches: tab(true)
  },
  { id: "closeTab", keys: "Ctrl+W", description: "Close the tab", group: "View", matches: ctrl("w") },
  {
    id: "inspector",
    keys: "Ctrl+Alt+I",
    description: "Show or hide scene details (status, POV, tags, synopsis)",
    group: "View",
    matches: ctrl("i", { alt: true, code: "KeyI" }),
  },
  {
    id: "review",
    keys: "Ctrl+Alt+R",
    description: "Show or hide the AI review of the scene",
    group: "View",
    matches: ctrl("r", { alt: true, code: "KeyR" }),
  },
  {
    id: "typewriter",
    keys: "Ctrl+Shift+T",
    description: "Typewriter mode: keep the cursor line centred",
    group: "View",
    matches: ctrl("t", { shift: true }),
  },
  {
    id: "focus",
    keys: "Ctrl+Shift+F",
    description: "Focus mode: dim all but the current paragraph or sentence",
    group: "View",
    matches: ctrl("f", { shift: true }),
  },

  { keys: "↑ / ↓", description: "Previous or next row", group: "Binder" },
  { keys: "→ / ←", description: "Expand or collapse a chapter", group: "Binder" },
  { keys: "Enter", description: "Open the scene", group: "Binder" },
  { keys: "Ctrl+click", description: "Open the scene in a new tab", group: "Binder" },
  { keys: "F2", description: "Rename", group: "Binder" },
  { keys: "Alt+↑ / Alt+↓", description: "Move the scene or chapter", group: "Binder" },
  { keys: IS_MAC ? "⌫" : "Delete", description: "Move to the trash", group: "Binder" },

  { keys: "Ctrl+F", description: "Find and replace in the scene", group: "Editor" },
  { keys: "Ctrl+G / F3", description: "Next match (add Shift for previous)", group: "Editor" },
  { keys: "Ctrl+D", description: "Select the next occurrence of the selection", group: "Editor" },
  { keys: "Ctrl+Alt+G", description: "Go to line", group: "Editor" },
  { keys: "[[", description: "Link to a note or scene", group: "Editor" },
  { keys: "Ctrl+Enter / Ctrl+click", description: "Open the [[link]]", group: "Editor" },
  { keys: "Ctrl+Z", description: "Undo", group: "Editor" },
  { keys: IS_MAC ? "Ctrl+Shift+Z" : "Ctrl+Y / Ctrl+Shift+Z", description: "Redo", group: "Editor" },
];

/** All shortcuts, with their keys written as the system does. */
export const SHORTCUTS = ALL.map((s) => ({ ...s, keys: shortcutText(s.keys) }));

/** The keys of an app shortcut. */
export function keysOf(id: ShortcutId) {
  return SHORTCUTS.find((s) => s.id === id)?.keys ?? "";
}

/** The app shortcut a keydown triggers, if any. */
export function matchShortcut(e: KeyboardEvent): ShortcutId | null {
  return SHORTCUTS.find((s) => s.matches?.(e))?.id ?? null;
}
