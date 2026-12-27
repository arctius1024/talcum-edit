// The same Unicode properties as Rust's `is_alphanumeric` and `split_whitespace`; `\s` differs slightly.
const WORDLIKE = /[\p{Alphabetic}\p{N}]/u;
const SPACE = /\p{White_Space}+/u;

/**
 * Counts whitespace-separated tokens containing at least one letter or digit,
 * so bare markdown markers (`#`, `-`, `*`) are not counted. Must stay in sync
 * with `count_words` in `src-tauri/src/lib.rs`.
 */
export function countWords(text: string): number {
  let n = 0;
  for (const token of text.split(SPACE)) {
    if (WORDLIKE.test(token)) n++;
  }
  return n;
}
