const WORDLIKE = /[\p{L}\p{N}]/u;

/**
 * Counts whitespace-separated tokens containing at least one letter or digit,
 * so bare markdown markers (`#`, `-`, `*`) are not counted. Must stay in sync
 * with `count_words` in `src-tauri/src/lib.rs`.
 */
export function countWords(text: string): number {
  let n = 0;
  for (const token of text.split(/\s+/)) {
    if (WORDLIKE.test(token)) n++;
  }
  return n;
}
