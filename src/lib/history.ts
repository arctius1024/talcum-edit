import type { DayStats } from "./api.ts";

/** The local calendar date as `YYYY-MM-DD`, matching history keys. */
export function localDate(d = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** The `n` dates ending today, oldest first. */
function lastDates(n: number, today = new Date()): string[] {
  const dates: string[] = [];
  const d = new Date(today);
  for (let i = 0; i < n; i++) {
    dates.unshift(localDate(d));
    d.setDate(d.getDate() - 1);
  }
  return dates;
}

/** Net words over the last `n` days including today. */
export function sumLastDays(days: Record<string, DayStats>, n: number, today = new Date()): number {
  return lastDates(n, today).reduce((sum, date) => sum + (days[date]?.words ?? 0), 0);
}

/**
 * Consecutive days meeting `goal`, ending today — or yesterday, so a streak
 * isn't shown as broken before today's words are written.
 */
export function streak(days: Record<string, DayStats>, goal: number, today = new Date()): number {
  const met = (date: string) => (days[date]?.words ?? 0) >= goal;
  const d = new Date(today);
  if (!met(localDate(d))) d.setDate(d.getDate() - 1);
  let n = 0;
  while (met(localDate(d))) {
    n++;
    d.setDate(d.getDate() - 1);
  }
  return n;
}
