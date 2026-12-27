import assert from "node:assert/strict";
import { test } from "node:test";
import { countWords } from "#lib/wordcount.ts";
import cases from "./wordcount.json" with { type: "json" };

// The Rust side runs the same cases.
test("counts words as the backend does", () => {
  for (const [text, words] of cases) assert.equal(countWords(text), words, JSON.stringify(text));
});
