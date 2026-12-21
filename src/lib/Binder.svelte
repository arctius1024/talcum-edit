<script lang="ts">
  import { tick } from "svelte";
  import type { Manifest } from "./api";

  let {
    manifest,
    activeId,
    counts,
    onSelect,
    onAddScene,
    onAddChapter,
    onRenameProject,
    onRenameChapter,
    onRenameScene,
    onMoveChapter,
    onMoveScene,
    onDeleteChapter,
    onDeleteScene,
  }: {
    manifest: Manifest;
    activeId: string | null;
    counts: Record<string, number>;
    onSelect: (sceneId: string) => void;
    onAddScene: (ci: number) => void;
    onAddChapter: () => void;
    onRenameProject: (title: string) => void;
    onRenameChapter: (ci: number, title: string) => void;
    onRenameScene: (ci: number, si: number, title: string) => void;
    onMoveChapter: (ci: number, delta: number) => void;
    onMoveScene: (ci: number, si: number, delta: number) => void;
    onDeleteChapter: (ci: number) => void;
    onDeleteScene: (ci: number, si: number) => void;
  } = $props();

  // Id of the item being renamed ("project", a chapter id or a scene id).
  let editingId = $state<string | null>(null);
  let draft = $state("");

  async function startRename(id: string, current: string) {
    editingId = id;
    draft = current;
    await tick();
    const input = document.querySelector<HTMLInputElement>(".binder input.rename");
    input?.select();
  }

  function commitRename(apply: (title: string) => void) {
    const title = draft.trim();
    editingId = null;
    if (title) apply(title);
  }

  function renameKeys(e: KeyboardEvent, apply: (title: string) => void) {
    if (e.key === "Enter") commitRename(apply);
    else if (e.key === "Escape") editingId = null;
  }

  const chapterWords = (ci: number) =>
    manifest.chapters[ci].scenes.reduce((sum, s) => sum + (counts[s.file] ?? 0), 0);
</script>

{#snippet renamer(apply: (title: string) => void)}
  <!-- svelte-ignore a11y_autofocus -->
  <input
    class="rename"
    bind:value={draft}
    autofocus
    onkeydown={(e) => renameKeys(e, apply)}
    onblur={() => commitRename(apply)}
  />
{/snippet}

<nav class="binder">
  <header>
    {#if editingId === "project"}
      {@render renamer(onRenameProject)}
    {:else}
      <h1 ondblclick={() => startRename("project", manifest.title)} title="Double-click to rename">
        {manifest.title}
      </h1>
    {/if}
  </header>

  <ol class="chapters">
    {#each manifest.chapters as chapter, ci (chapter.id)}
      <li class="chapter">
        <div class="row chapter-row">
          {#if editingId === chapter.id}
            {@render renamer((t) => onRenameChapter(ci, t))}
          {:else}
            <span class="title" ondblclick={() => startRename(chapter.id, chapter.title)} role="heading" aria-level="2">
              {chapter.title}
            </span>
            <span class="count">{chapterWords(ci).toLocaleString()}</span>
            <span class="actions">
              <button title="Move chapter up" onclick={() => onMoveChapter(ci, -1)}>▲</button>
              <button title="Move chapter down" onclick={() => onMoveChapter(ci, 1)}>▼</button>
              <button title="Add scene" onclick={() => onAddScene(ci)}>＋</button>
              <button title="Delete chapter" onclick={() => onDeleteChapter(ci)}>✕</button>
            </span>
          {/if}
        </div>

        <ol class="scenes">
          {#each chapter.scenes as scene, si (scene.id)}
            <li>
              <div class={["row scene-row", { active: scene.id === activeId }]}>
                {#if editingId === scene.id}
                  {@render renamer((t) => onRenameScene(ci, si, t))}
                {:else}
                  <span class={["status", scene.status]} title={scene.status}></span>
                  <button
                    class="title"
                    onclick={() => onSelect(scene.id)}
                    ondblclick={() => startRename(scene.id, scene.title)}
                  >
                    {scene.title}
                  </button>
                  <span class="count">{(counts[scene.file] ?? 0).toLocaleString()}</span>
                  <span class="actions">
                    <button title="Move scene up" onclick={() => onMoveScene(ci, si, -1)}>▲</button>
                    <button title="Move scene down" onclick={() => onMoveScene(ci, si, 1)}>▼</button>
                    <button title="Delete scene" onclick={() => onDeleteScene(ci, si)}>✕</button>
                  </span>
                {/if}
              </div>
            </li>
          {/each}
        </ol>
      </li>
    {/each}
  </ol>

  <button class="add-chapter" onclick={onAddChapter}>＋ New chapter</button>
</nav>

<style>
  .binder {
    height: 100%;
    overflow-y: auto;
    background: var(--bg-panel);
    border-right: 1px solid var(--border);
    padding: 1rem 0.5rem;
    user-select: none;
  }

  header {
    padding: 0 0.5rem 0.75rem;
  }

  h1 {
    font-size: 1.05rem;
    font-weight: 600;
    margin: 0;
    cursor: default;
  }

  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .chapter {
    margin-bottom: 0.75rem;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.2rem 0.5rem;
    border-radius: 4px;
    min-height: 1.9rem;
  }

  .chapter-row .title {
    font-weight: 600;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-muted);
  }

  .scene-row {
    padding-left: 1.1rem;
  }

  .scene-row:hover {
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .scene-row.active {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    padding: 0;
  }

  .status {
    flex: none;
    width: 0.45rem;
    height: 0.45rem;
    margin-right: 0.2rem;
    border-radius: 50%;
    border: 1.5px solid var(--fg-muted);
  }

  .status.revised {
    border-color: var(--accent);
    background: linear-gradient(to right, var(--accent) 50%, transparent 50%);
  }

  .status.final {
    border-color: var(--accent);
    background: var(--accent);
  }

  .count {
    font-size: 0.75rem;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }

  .actions {
    display: none;
  }

  .row:hover .actions {
    display: flex;
  }

  .row:hover .count {
    display: none;
  }

  .actions button {
    font-size: 0.7rem;
    color: var(--fg-muted);
    padding: 0.1rem 0.25rem;
    border-radius: 3px;
  }

  .actions button:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 10%, transparent);
  }

  input.rename {
    flex: 1;
    min-width: 0;
    background: var(--bg);
    border: 1px solid var(--accent);
    border-radius: 3px;
    padding: 0.1rem 0.3rem;
  }

  .add-chapter {
    width: 100%;
    text-align: left;
    padding: 0.4rem 0.5rem;
    color: var(--fg-muted);
    border-radius: 4px;
  }

  .add-chapter:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }
</style>
