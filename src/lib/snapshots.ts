import type { SnapshotKind } from "./api.ts";

/**
 * Whether one edit removed enough text to snapshot first: at least 50 words,
 * or at least 20% of the scene when that is 10 words or more.
 */
export function isLargeDeletion(removedWords: number, sceneWords: number) {
  return removedWords >= 50 || (removedWords >= 10 && removedWords >= sceneWords * 0.2);
}

export const KIND_LABELS: Record<SnapshotKind, string> = {
  manual: "Manual",
  session: "Start of session",
  deletion: "Before a large deletion",
  restore: "Before a restore",
  external: "Before an outside change",
  replace: "Before a project-wide replace",
  links: "Before links were updated",
};

/** "14:05" today, "Mon 14:05" within a week, else "3 Dec 2026, 14:05". */
export function formatTime(ms: number, now = new Date()) {
  const d = new Date(ms);
  const time = d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  if (d.toDateString() === now.toDateString()) return time;
  if (now.getTime() - ms < 6 * 86_400_000 && ms <= now.getTime()) {
    return `${d.toLocaleDateString(undefined, { weekday: "short" })} ${time}`;
  }
  return `${d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" })}, ${time}`;
}
