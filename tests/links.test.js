import assert from "node:assert/strict";
import { test } from "node:test";
import { relink } from "#lib/links.ts";

const note = (title, group = "Characters") => ({ kind: "note", file: `notes/${group}/${title}.md`, group, title });
const scene = (file, group, title) => ({ kind: "scene", file, group, title });
const linksIn = (file, ...texts) => ({ file, count: texts.length, matches: texts.map((text) => ({ text })) });

test("a renamed note takes its links along, whatever their case, heading or text", () => {
  const { changes, files } = relink(
    [linksIn("a.md", "[[Mara]]", "[[mara#Past|her]]"), linksIn("b.md", "[[Quay]]", "[[Nobody]]")],
    [note("Mara"), note("Quay", "Places")],
    [note("Mara Berg"), note("Quay", "Places")],
    { "notes/Characters/Mara.md": "notes/Characters/Mara Berg.md" },
  );
  assert.deepEqual(changes, [
    { from: "Mara", to: "Mara Berg" },
    { from: "mara", to: "Mara Berg" },
  ]);
  assert.deepEqual(files, ["a.md"]);
});

test("nothing changes for links that still refer to the same thing", () => {
  const before = [scene("a.md", "Chapter 1", "Opening"), scene("b.md", "Chapter 1", "Storm")];
  const after = [scene("b.md", "Chapter 2", "Storm"), scene("a.md", "Chapter 1", "Opening")];
  const links = [linksIn("a.md", "[[Storm]]"), linksIn("b.md", "[[Opening]]", "[[Missing]]")];
  assert.deepEqual(relink(links, before, after, {}), { changes: [], files: [] });
});

test("a link is told apart from something new that would take its title", () => {
  const sketch = scene("k.md", "Sketches", "Scene 1");
  const { changes } = relink(
    [linksIn("a.md", "[[Scene 1]]")],
    [sketch],
    [scene("new.md", "Chapter 2", "Scene 1"), sketch],
    {},
  );
  assert.deepEqual(changes, [{ from: "Scene 1", to: "Sketches/Scene 1" }]);
});

test("titles that trade places trade links", () => {
  const { changes } = relink(
    [linksIn("c.md", "[[One]]", "[[Two]]")],
    [scene("a.md", "Ch", "One"), scene("b.md", "Ch", "Two")],
    [scene("a.md", "Ch", "Two"), scene("b.md", "Ch", "One")],
    {},
  );
  assert.deepEqual(changes, [
    { from: "One", to: "Two" },
    { from: "Two", to: "One" },
  ]);
});

test("a link is left alone if nothing can refer to its target any more", () => {
  const links = [linksIn("b.md", "[[Storm]]")];
  const before = [scene("a.md", "Ch", "Storm")];
  assert.deepEqual(relink(links, before, [scene("a.md", "Ch", "Storm [old]")], {}).changes, []);
  assert.deepEqual(relink(links, before, [], {}).changes, []);
});
