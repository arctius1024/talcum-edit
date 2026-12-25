import type { Dismissal, Finding } from "./api.ts";

export const CATEGORY_LABELS: Record<string, string> = {
  continuity: "Continuity",
  "point-of-view": "Point of view",
  clarity: "Clarity",
  prose: "Prose",
  grammar: "Grammar",
  other: "Other",
};

// prettier-ignore
const FOLD: Record<string, string> = {
  "“": '"', "”": '"', "„": '"', "‘": "'", "’": "'", "‚": "'",
  "–": "-", "—": "-", "…": "...", "*": "", _: "",
};

/** Evens out what models tend to change when quoting; `at[i]` is where character `i` came from. */
function fold(text: string) {
  let folded = "";
  const at: number[] = [];
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    const to = /\s/.test(c) ? (folded.endsWith(" ") ? "" : " ") : (FOLD[c] ?? c);
    for (const f of to) {
      folded += f;
      at.push(i);
    }
  }
  return { folded, at };
}

export interface TextRange {
  from: number;
  to: number;
}

/** Prepares `text` for finding quotes in it; whitespace, emphasis and typographic punctuation may differ. */
export function quoteFinder(text: string): (quote: string) => TextRange | null {
  const { folded, at } = fold(text);
  return (quote) => {
    const wanted = fold(quote).folded.trim();
    // Models sometimes put quotation marks around a passage.
    for (const q of [wanted, wanted.replace(/^["']+|["']+$/g, "").trim()]) {
      const start = q ? folded.indexOf(q) : -1;
      if (start >= 0) return { from: at[start], to: at[start + q.length - 1] + 1 };
    }
    return null;
  };
}

/** The dismissal that hides a finding; without a quote, the explanation identifies it. */
export const dismissalOf = (file: string, f: Finding): Dismissal => ({
  file,
  category: f.category,
  quote: f.quote || f.explanation,
  relatedQuote: f.relatedQuote,
});

/** Shortest passage that counts as the same when it is only part of the other. */
const MIN_PARTIAL = 15;

function samePassage(a: string | null, b: string | null) {
  if (!a || !b) return !a && !b;
  const [short, long] = [fold(a).folded.trim(), fold(b).folded.trim()].sort((x, y) => x.length - y.length);
  return short === long || (short.length >= MIN_PARTIAL && long.includes(short));
}

/** Whether two dismissals mean the same finding: reviews may quote more or less, or swap the two passages. */
export function sameDismissal(a: Dismissal, b: Dismissal) {
  if (a.file !== b.file || a.category !== b.category) return false;
  return (
    (samePassage(a.quote, b.quote) && samePassage(a.relatedQuote, b.relatedQuote)) ||
    (samePassage(a.quote, b.relatedQuote) && samePassage(a.relatedQuote, b.quote))
  );
}

/** Whether an address is on this machine or the local network, going by its form. */
export function isLocalAddress(url: string) {
  let host: string;
  try {
    host = new URL(url).hostname.replace(/^\[|\]$/g, "");
  } catch {
    return false;
  }
  if (host.includes(":")) return host === "::1" || /^f[cd]|^fe[89ab]/i.test(host);
  if (/^\d+(\.\d+){3}$/.test(host)) return /^(127|10|192\.168|169\.254|172\.(1[6-9]|2\d|3[01]))\./.test(host);
  return !host.includes(".") || /\.(local|lan|home\.arpa|internal)$/i.test(host);
}

/** "0:42", "3:05" */
export function formatElapsed(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
