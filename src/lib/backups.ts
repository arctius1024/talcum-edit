import { localDate } from "./history.ts";

/** Choices for minutes between backups; 0 backs up only when opening and closing. */
export const BACKUP_INTERVALS = [
  { minutes: 10, label: "Every 10 minutes" },
  { minutes: 30, label: "Every 30 minutes" },
  { minutes: 60, label: "Every hour" },
  { minutes: 0, label: "Only when opening and closing the project" },
];

let lastNamed = 0;

/**
 * A new backup's folder name: local time as `YYYY-MM-DD_HHMMSS` (checked by
 * the Rust side). Never the same twice, as a restore makes two in quick succession.
 */
export function backupName(): string {
  lastNamed = Math.max(Date.now(), lastNamed + 1000);
  const d = new Date(lastNamed);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${localDate(d)}_${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`;
}

/** The local time a backup name stands for, in unix ms. */
export function backupTime(name: string): number {
  const [y, mo, d, h, mi, s] = name.match(/^\d{4}|\d\d/g)!.map(Number);
  return new Date(y, mo - 1, d, h, mi, s).getTime();
}

export function formatSize(bytes: number) {
  if (bytes < 1024) return `${bytes} bytes`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}
