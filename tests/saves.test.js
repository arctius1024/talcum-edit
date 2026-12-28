import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { saveQueue } from "#lib/saves.ts";

/** A stand-in for the backend: files on disk, what Talcum last saw of them, and the trash. */
let disk, seen, trash, broken, states;

const commands = {
  read_scene: ({ file }) => (seen[file] = disk[file]),
  write_scene: ({ file, content, force }) => {
    if (broken.has(file)) throw "disk full";
    if (!force && disk[file] !== seen[file]) throw `conflict: ${file} changed on disk`;
    disk[file] = seen[file] = content;
  },
  stash_version: ({ file, content, label }) => trash.push([file, label, content]),
  stash_note: ({ file, content }) => trash.push([file, content]),
};

beforeEach(() => {
  [disk, seen, trash, broken, states] = [{}, {}, [], new Set(), []];
  globalThis.window = { __TAURI_INTERNALS__: { invoke: async (name, args) => commands[name](args) } };
});

const queue = (options = {}) =>
  saveQueue({
    keepMine: () => assert.fail("no conflict expected"),
    onLoad: () => assert.fail("nothing to load"),
    onState: (s) => states.push(s.status),
    ...options,
  });

test("a scene that can't be saved is kept while another is written", async () => {
  const saves = queue();
  broken.add("a.md");
  saves.put("/p", "a.md", "A");
  await saves.flush();
  saves.put("/p", "b.md", "B");
  await saves.flush();
  assert.equal(disk["b.md"], "B");
  assert.equal(states.at(-1), "error");
  assert.equal(saves.text("/p", "a.md"), "A");

  broken.clear();
  await saves.flush();
  assert.equal(disk["a.md"], "A");
  assert.equal(states.at(-1), "saved");
  assert.ok(saves.isEmpty());
});

test("flush waits for a save under way", async () => {
  const saves = queue();
  saves.put("/p", "a.md", "1");
  saves.flush();
  saves.put("/p", "a.md", "2");
  await saves.flush();
  assert.equal(disk["a.md"], "2");
  assert.equal(states.at(-1), "saved");
});

test("text typed while another file is saved isn't lost", async () => {
  const saves = queue();
  saves.put("/p", "a.md", "A");
  saves.put("/p", "b.md", "B");
  const flushed = saves.flush();
  await Promise.resolve(); // a.md is being saved
  saves.put("/p", "b.md", "B, typed on");
  await flushed;
  assert.equal(disk["b.md"], "B, typed on");
  assert.ok(saves.isEmpty());
});

test("a failed save doesn't replace newer text", async () => {
  const saves = queue();
  broken.add("a.md");
  saves.put("/p", "a.md", "old");
  const flushed = saves.flush();
  await Promise.resolve(); // the save has started
  saves.put("/p", "a.md", "new");
  await flushed;
  assert.equal(saves.text("/p", "a.md"), "new");
});

for (const file of ["a.md", "notes/Characters/Mara.md"]) {
  test(`a conflict over ${file} keeps both versions`, async () => {
    let saves;
    let keep = true;
    const loaded = [];
    saves = queue({
      keepMine: async () => {
        saves.put("/p", file, "mine, typed on");
        return keep;
      },
      onLoad: async (chosen, mine) => loaded.push([chosen.text, mine]),
    });
    const change = () => {
      seen[file] = "before";
      disk[file] = "theirs";
      saves.put("/p", file, "mine");
    };
    change();
    await saves.flush();
    assert.equal(disk[file], "mine, typed on");
    assert.equal(trash.pop().at(-1), "theirs");

    keep = false;
    change();
    await saves.flush();
    assert.equal(disk[file], "theirs");
    assert.equal(trash.pop().at(-1), "mine, typed on");
    assert.deepEqual(loaded, [["theirs", "mine, typed on"]]);
    assert.ok(saves.isEmpty());
  });
}

test("a conflict that can't be settled keeps the unsaved text", async () => {
  const saves = queue({ keepMine: async () => true });
  commands.stash_version = () => {
    throw "disk full";
  };
  seen["a.md"] = "before";
  disk["a.md"] = "theirs";
  saves.put("/p", "a.md", "mine");
  await saves.flush();
  assert.equal(saves.text("/p", "a.md"), "mine");
  assert.equal(disk["a.md"], "theirs");
  assert.equal(states.at(-1), "error");
});
