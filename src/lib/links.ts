import type { LinkChange, SceneMatches, SearchMatch } from "./api.ts";

/** Something a `[[link]]` can point to. */
export interface LinkTarget {
  kind: "note" | "scene";
  /** A note's project path or a scene's file name; identifies the target. */
  file: string;
  /** The note's folder or the scene's chapter. */
  group: string;
  title: string;
}

/** Must match `LINK` in `src-tauri/src/links.rs`. Groups: target, `#heading`, `|text`. */
export const LINK = /\[\[([^\[\]|#\r\n]+)(#[^\[\]|\r\n]*)?(\|[^\[\]\r\n]*)?\]\]/g;

const fold = (s: string) => s.trim().normalize().toLowerCase();

const qualified = (t: LinkTarget) => (t.group ? `${t.group}/${t.title}` : t.title);

/**
 * What a link's target refers to, ignoring case: a title, or `Folder/Title` /
 * `Chapter/Scene` where titles repeat. The first match wins, so notes
 * (listed first) go before scenes.
 */
export function resolveLink(targets: LinkTarget[], target: string): LinkTarget | null {
  const name = fold(target).replace(/^notes\//, "");
  return (
    targets.find((t) => fold(t.title) === name) ??
    targets.find((t) => fold(qualified(t)) === name) ??
    null
  );
}

/** The shortest target that refers to `to`, or null if none does (e.g. its title contains `]`). */
export function linkTo(targets: LinkTarget[], to: LinkTarget): string | null {
  for (const name of [to.title, qualified(to)]) {
    if (/^[^\[\]|#\r\n]+$/.test(name) && resolveLink(targets, name)?.file === to.file) return name;
  }
  return null;
}

/** The target of a `[[link]]` found by a search for links. */
const targetOf = (link: SearchMatch) => link.text.slice(2, -2).split(/[|#]/, 1)[0].trim();

/**
 * How links must change to still refer to the same things after `before`
 * became `after`. `renamed` maps the files that changed name.
 */
export function relink(
  links: SceneMatches[],
  before: LinkTarget[],
  after: LinkTarget[],
  renamed: Record<string, string>,
): { changes: LinkChange[]; files: string[] } {
  const changes = new Map<string, string>();
  for (const from of new Set(links.flatMap((f) => f.matches.map(targetOf)))) {
    const old = resolveLink(before, from);
    if (!old) continue;
    const file = renamed[old.file] ?? old.file;
    if (resolveLink(after, from)?.file === file) continue;
    const target = after.find((t) => t.file === file);
    const to = target && linkTo(after, target);
    if (to) changes.set(from, to);
  }
  return {
    changes: [...changes].map(([from, to]) => ({ from, to })),
    files: links.filter((f) => f.matches.some((m) => changes.has(targetOf(m)))).map((f) => f.file),
  };
}

export interface Backlink {
  /** Where the link is. */
  source: LinkTarget;
  match: SearchMatch;
}

/** The links to `file` from other scenes and notes. */
export function backlinksTo(links: SceneMatches[], targets: LinkTarget[], file: string): Backlink[] {
  return links.flatMap((f) => {
    const source = targets.find((t) => t.file === f.file);
    if (!source || f.file === file) return [];
    return f.matches
      .filter((m) => resolveLink(targets, targetOf(m))?.file === file)
      .map((match) => ({ source, match }));
  });
}

/** Whether `target` is a note in `folder` or a folder inside it. */
export const isNoteIn = (target: LinkTarget, folder: string) =>
  target.kind === "note" && (target.group === folder || target.group.startsWith(`${folder}/`));

/** The notes that `file` links to, each once, in the order they first appear. */
export function linkedNotes(links: SceneMatches[], targets: LinkTarget[], file: string): LinkTarget[] {
  const matches = links.find((f) => f.file === file)?.matches ?? [];
  const found = matches.map((m) => resolveLink(targets, targetOf(m))).filter((t) => t?.kind === "note");
  return [...new Set(found as LinkTarget[])];
}
