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

export interface Day {
  /** `YYYY-MM-DD` */
  date: string;
  words: number;
}

/** The last `n` days including today, oldest first; days without an entry have 0 words. */
export function lastDays(days: Record<string, DayStats>, n: number, today = new Date()): Day[] {
  return lastDates(n, today).map((date) => ({ date, words: days[date]?.words ?? 0 }));
}

/** The day with the most words, the latest one if tied; null if no words were added on any day. */
export function bestDay(days: Record<string, DayStats>): Day | null {
  let best: Day | null = null;
  for (const date of Object.keys(days).sort()) {
    const { words } = days[date];
    if (words > 0 && words >= (best?.words ?? 0)) best = { date, words };
  }
  return best;
}

/**
 * Net words per day over the last `n` days including today, or since the first
 * recorded day if that is more recent. `days` is how many were averaged.
 */
export function dailyAverage(
  days: Record<string, DayStats>,
  n: number,
  today = new Date(),
): { words: number; days: number } {
  const dates = lastDates(n, today);
  const first = Object.keys(days).sort()[0];
  const counted = first === undefined ? 0 : dates.filter((date) => date >= first).length;
  return { words: counted ? sumLastDays(days, counted, today) / counted : 0, days: counted };
}

/** The date `remaining` more words are reached at `perDay` words a day; null if never. */
export function finishDate(remaining: number, perDay: number, today = new Date()): Date | null {
  if (perDay <= 0) return null;
  const date = new Date(today);
  date.setDate(date.getDate() + Math.ceil(remaining / perDay));
  return Number.isNaN(date.getTime()) ? null : date;
}

/** Round axis values from at or below `min` to at or above `max` (which spans 0), about four steps apart. */
export function axisTicks(min: number, max: number): number[] {
  max = Math.max(max, 4); // an axis even without any words
  const rough = (max - min) / 4;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = power * ([1, 2, 5, 10].find((m) => m * power >= rough) ?? 10);
  const ticks: number[] = [];
  for (let i = Math.floor(min / step); i <= Math.ceil(max / step); i++) ticks.push(i * step);
  return ticks;
}
