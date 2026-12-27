import assert from "node:assert/strict";
import { test } from "node:test";
import { renumbered } from "#lib/binder.ts";

test("renumbers only chapters called Chapter N, in order", () => {
  assert.deepEqual(
    renumbered(["Prologue", "Chapter 3: The Storm", "Chapter One", "chapter 1", "Chapter 2nd", "Chapter 1.5", "Chapter 7"]),
    ["Prologue", "Chapter 1: The Storm", "Chapter One", "chapter 2", "Chapter 2nd", "Chapter 1.5", "Chapter 3"],
  );
});

test("keeps leading zeros", () => {
  assert.deepEqual(renumbered(["Chapter 02", "Chapter 01"]), ["Chapter 01", "Chapter 02"]);
});
