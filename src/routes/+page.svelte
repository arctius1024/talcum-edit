<script lang="ts">
  import { onMount, tick } from "svelte";
  import { ask, message, open } from "@tauri-apps/plugin-dialog";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Binder from "#lib/Binder.svelte";
  import Editor from "#lib/Editor.svelte";
  import GoalPopover from "#lib/GoalPopover.svelte";
  import * as api from "#lib/api.ts";
  import type { Manifest } from "#lib/api.ts";
  import { countWords } from "#lib/wordcount.ts";

  const LAST_PROJECT_KEY = "talcum.lastProject";
  const SAVE_DELAY_MS = 800;

  let root = $state<string | null>(null);
  let manifest = $state<Manifest | null>(null);
  let counts = $state<Record<string, number>>({});
  let activeId = $state<string | null>(null);
  let saveStatus = $state<"saved" | "pending" | "saving" | "error">("saved");
  let saveError = $state("");
  let sessionStart = $state(0);
  let showBinder = $state(true);
  let typewriter = $state(false);
  let showGoals = $state(false);
  let editor = $state<ReturnType<typeof Editor>>();

  const total = $derived(Object.values(counts).reduce((a, b) => a + b, 0));
  /** Fraction of the project goal reached, capped at 1; null when no goal is set. */
  const goalProgress = $derived(manifest?.wordGoal ? Math.min(total / manifest.wordGoal, 1) : null);
  const active = $derived(findScene(activeId));

  function findScene(id: string | null) {
    if (!manifest || !id) return null;
    for (const [ci, chapter] of manifest.chapters.entries()) {
      const si = chapter.scenes.findIndex((s) => s.id === id);
      if (si >= 0) return { ci, si, chapter, scene: chapter.scenes[si] };
    }
    return null;
  }

  // ---- Autosave -----------------------------------------------------------

  let pending: { root: string; file: string; text: string } | null = null;
  let saveTimer: ReturnType<typeof setTimeout> | undefined;

  function onEdit(text: string) {
    if (!root || !active) return;
    counts[active.scene.file] = countWords(text);
    pending = { root, file: active.scene.file, text };
    saveStatus = "pending";
    clearTimeout(saveTimer);
    saveTimer = setTimeout(flush, SAVE_DELAY_MS);
  }

  async function flush() {
    clearTimeout(saveTimer);
    const p = pending;
    if (!p) return;
    pending = null;
    saveStatus = "saving";
    try {
      await api.writeScene(p.root, p.file, p.text);
      if (!pending) saveStatus = "saved";
    } catch (e) {
      pending ??= p;
      saveStatus = "error";
      saveError = String(e);
    }
  }

  async function persistManifest() {
    if (!root || !manifest) return;
    try {
      await api.saveManifest(root, $state.snapshot(manifest));
    } catch (e) {
      await message(String(e), { title: "Could not save project", kind: "error" });
    }
  }

  // ---- Project & scene loading ---------------------------------------------

  async function loadProject(path: string) {
    await flush();
    let project: api.Project;
    try {
      project = await api.openProject(path);
    } catch (e) {
      localStorage.removeItem(LAST_PROJECT_KEY);
      await message(String(e), { title: "Could not open project", kind: "error" });
      return;
    }
    root = project.root;
    manifest = project.manifest;
    counts = project.wordCounts;
    sessionStart = Object.values(project.wordCounts).reduce((a, b) => a + b, 0);
    activeId = null;
    showGoals = false;
    localStorage.setItem(LAST_PROJECT_KEY, project.root);
    await getCurrentWindow().setTitle(`${project.manifest.title} — Talcum`);
    await tick(); // let the editor mount
    const first = project.manifest.chapters.flatMap((c) => c.scenes)[0];
    if (first) await selectScene(first.id);
  }

  async function chooseProject() {
    const dir = await open({ directory: true, title: "Open or create a project folder" });
    if (typeof dir === "string") await loadProject(dir);
  }

  async function selectScene(id: string) {
    if (!root || id === activeId) return;
    await flush();
    const found = findScene(id);
    if (!found) return;
    const text = await api.readScene(root, found.scene.file);
    activeId = id;
    editor?.load(id, text);
  }

  // ---- Binder operations ----------------------------------------------------

  async function addScene(ci: number) {
    if (!root || !manifest) return;
    const chapter = manifest.chapters[ci];
    const scene = await api.newScene(root, `Scene ${chapter.scenes.length + 1}`);
    chapter.scenes.push(scene);
    counts[scene.file] = 0;
    await persistManifest();
    await selectScene(scene.id);
  }

  async function addChapter() {
    if (!root || !manifest) return;
    const scene = await api.newScene(root, "Scene 1");
    manifest.chapters.push({
      id: await api.generateId(),
      title: `Chapter ${manifest.chapters.length + 1}`,
      scenes: [scene],
    });
    counts[scene.file] = 0;
    await persistManifest();
    await selectScene(scene.id);
  }

  async function renameProject(title: string) {
    if (!manifest) return;
    manifest.title = title;
    await getCurrentWindow().setTitle(`${title} — Talcum`);
    await persistManifest();
  }

  async function setWordGoal(wordGoal: number | null) {
    if (!manifest) return;
    showGoals = false;
    manifest.wordGoal = wordGoal;
    await persistManifest();
  }

  async function renameChapter(ci: number, title: string) {
    manifest!.chapters[ci].title = title;
    await persistManifest();
  }

  async function renameScene(ci: number, si: number, title: string) {
    manifest!.chapters[ci].scenes[si].title = title;
    await persistManifest();
  }

  async function moveChapter(ci: number, delta: number) {
    const chapters = manifest!.chapters;
    const target = ci + delta;
    if (target < 0 || target >= chapters.length) return;
    [chapters[ci], chapters[target]] = [chapters[target], chapters[ci]];
    await persistManifest();
  }

  /** Moves a scene within its chapter, spilling into the neighbouring chapter at the edges. */
  async function moveScene(ci: number, si: number, delta: number) {
    const chapters = manifest!.chapters;
    const [scene] = chapters[ci].scenes.splice(si, 1);
    let tci = ci;
    let tsi = si + delta;
    if (tsi < 0) {
      tci = ci - 1;
      tsi = tci >= 0 ? chapters[tci].scenes.length : 0;
    } else if (tsi > chapters[ci].scenes.length) {
      tci = ci + 1;
      tsi = 0;
    }
    if (tci < 0 || tci >= chapters.length) {
      chapters[ci].scenes.splice(si, 0, scene);
      return;
    }
    chapters[tci].scenes.splice(tsi, 0, scene);
    await persistManifest();
  }

  async function trash(sceneIds: string[]) {
    if (!root || !manifest) return;
    const wasActive = activeId !== null && sceneIds.includes(activeId);
    if (wasActive) {
      await flush();
      activeId = null;
    }
    for (const id of sceneIds) {
      const found = findScene(id);
      if (!found) continue;
      await api.trashScene(root, found.scene.file);
      delete counts[found.scene.file];
      editor?.forget(id);
    }
    if (wasActive) {
      const next = manifest.chapters.flatMap((c) => c.scenes).find((s) => !sceneIds.includes(s.id));
      if (next) await selectScene(next.id);
    }
  }

  async function deleteScene(ci: number, si: number) {
    const scene = manifest!.chapters[ci].scenes[si];
    if (!(await ask(`Move “${scene.title}” to the project trash?`, { kind: "warning" }))) return;
    await trash([scene.id]);
    manifest!.chapters[ci].scenes.splice(si, 1);
    await persistManifest();
  }

  async function deleteChapter(ci: number) {
    const chapter = manifest!.chapters[ci];
    const n = chapter.scenes.length;
    const prompt = `Move “${chapter.title}” and its ${n} scene${n === 1 ? "" : "s"} to the project trash?`;
    if (!(await ask(prompt, { kind: "warning" }))) return;
    await trash(chapter.scenes.map((s) => s.id));
    manifest!.chapters.splice(ci, 1);
    await persistManifest();
  }

  // ---- App lifecycle --------------------------------------------------------

  function onKeydown(e: KeyboardEvent) {
    if (!(e.ctrlKey || e.metaKey)) return;
    if (e.key === "s") {
      e.preventDefault();
      flush();
    } else if (e.key === "o") {
      e.preventDefault();
      chooseProject();
    } else if (e.key === "\\") {
      e.preventDefault();
      showBinder = !showBinder;
    } else if (e.shiftKey && e.key.toLowerCase() === "t") {
      e.preventDefault();
      typewriter = !typewriter;
    }
  }

  onMount(() => {
    const last = localStorage.getItem(LAST_PROJECT_KEY);
    if (last) loadProject(last);
    // Make sure the last keystrokes hit the disk before the window closes.
    const unlisten = getCurrentWindow().onCloseRequested(() => flush());
    return () => {
      unlisten.then((f) => f());
    };
  });
</script>

<svelte:window onkeydown={onKeydown} />

{#if root && manifest}
  <div class={["app", { "no-binder": !showBinder }]}>
    {#if showBinder}
      <Binder
        {manifest}
        {activeId}
        {counts}
        onSelect={selectScene}
        onAddScene={addScene}
        onAddChapter={addChapter}
        onRenameProject={renameProject}
        onRenameChapter={renameChapter}
        onRenameScene={renameScene}
        onMoveChapter={moveChapter}
        onMoveScene={moveScene}
        onDeleteChapter={deleteChapter}
        onDeleteScene={deleteScene}
      />
    {/if}

    <main class={{ empty: !active }}>
      <Editor bind:this={editor} onChange={onEdit} {typewriter} />
      {#if !active}
        <div class="empty-msg">Add a chapter to start writing.</div>
      {/if}
    </main>

    <footer class="status">
      <span class="scene-name">
        {#if active}{active.chapter.title} › {active.scene.title}{/if}
      </span>
      {#if active}
        <span>{(counts[active.scene.file] ?? 0).toLocaleString()} words</span>
      {/if}
      <span title="Words written this session">session {total - sessionStart >= 0 ? "+" : ""}{(total - sessionStart).toLocaleString()}</span>
      <span class="goal-anchor">
        <button
          class="goal-toggle"
          onclick={() => (showGoals = !showGoals)}
          title={manifest.wordGoal
            ? `${Math.max(manifest.wordGoal - total, 0).toLocaleString()} words to go — click to edit goal`
            : "Click to set a word goal"}
        >
          {total.toLocaleString()}{#if manifest.wordGoal} / {manifest.wordGoal.toLocaleString()}{/if} total
          {#if goalProgress !== null}
            <span class="pct">{Math.floor(goalProgress * 100)}%</span>
            <span class={["bar", { done: goalProgress >= 1 }]} style:--progress={goalProgress}></span>
          {/if}
        </button>
        {#if showGoals}
          <GoalPopover wordGoal={manifest.wordGoal} onSave={setWordGoal} onClose={() => (showGoals = false)} />
        {/if}
      </span>
      {#if typewriter}<span>typewriter</span>{/if}
      <span class="save {saveStatus}" title={saveStatus === "error" ? saveError : saveStatus}>●</span>
    </footer>
  </div>
{:else}
  <div class="welcome">
    <h1>Talcum</h1>
    <p>Choose a folder to open an existing project, or an empty folder to start a new one.</p>
    <button onclick={chooseProject}>Open project folder…</button>
  </div>
{/if}

<style>
  .app {
    display: grid;
    grid-template-columns: 260px 1fr;
    grid-template-rows: 1fr auto;
    height: 100vh;
  }

  .app.no-binder {
    grid-template-columns: 1fr;
  }

  main {
    position: relative;
    min-height: 0;
    min-width: 0;
  }

  main.empty :global(.cm-editor) {
    visibility: hidden;
  }

  .empty-msg {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--fg-muted);
  }

  .status {
    grid-column: 1 / -1;
    display: flex;
    gap: 1.25rem;
    align-items: center;
    padding: 0.3rem 0.9rem;
    font-size: 0.75rem;
    color: var(--fg-muted);
    border-top: 1px solid var(--border);
    background: var(--bg-panel);
    font-variant-numeric: tabular-nums;
  }

  .scene-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .goal-anchor {
    position: relative;
  }

  .goal-toggle {
    position: relative;
    display: flex;
    gap: 0.5rem;
    align-items: baseline;
    padding: 0.1rem 0.3rem 0.25rem;
    border-radius: 3px;
    font-variant-numeric: tabular-nums;
  }

  .goal-toggle:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .goal-toggle .bar {
    position: absolute;
    left: 0.3rem;
    right: 0.3rem;
    bottom: 0.05rem;
    height: 2px;
    border-radius: 1px;
    background: linear-gradient(
      to right,
      var(--accent) calc(var(--progress) * 100%),
      var(--border) calc(var(--progress) * 100%)
    );
  }

  .goal-toggle .bar.done {
    background: #6a9a5b;
  }

  .save.saved {
    color: #6a9a5b;
  }
  .save.pending,
  .save.saving {
    color: #c9a227;
  }
  .save.error {
    color: #c0392b;
  }

  .welcome {
    height: 100vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    font-family: var(--font-prose);
  }

  .welcome h1 {
    font-size: 2.5rem;
    font-weight: 400;
    margin: 0;
  }

  .welcome p {
    color: var(--fg-muted);
  }

  .welcome button {
    margin-top: 1rem;
    padding: 0.6rem 1.2rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg-panel);
    font-family: var(--font-ui);
  }

  .welcome button:hover {
    border-color: var(--accent);
  }
</style>
