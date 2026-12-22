<script module lang="ts">
  import type { SearchQuery } from "./api.ts";

  /** What the panel is searching for; kept by the parent so reopening it continues. */
  export interface SearchState extends SearchQuery {
    replacement: string;
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "./api.ts";

  let {
    root,
    search,
    titles,
    revision,
    busy,
    undoLabel,
    onUpdate,
    onOpen,
    onReplace,
    onUndo,
    onClose,
  }: {
    root: string;
    search: SearchState;
    /** Chapter and scene titles by scene file. */
    titles: Record<string, { chapter: string; scene: string }>;
    /** Changes when the project's text or structure is saved, to search again. */
    revision: number;
    busy: boolean;
    /** Describes the replace that can be undone, or "". */
    undoLabel: string;
    onUpdate: (patch: Partial<SearchState>) => void;
    onOpen: (file: string, match: api.SearchMatch) => void;
    /** Replaces every match in the given scenes. */
    onReplace: (scenes: api.SceneMatches[]) => void;
    onUndo: () => void;
    onClose: () => void;
  } = $props();

  const DELAY_MS = 200;

  let results = $state<api.SceneMatches[]>([]);
  /** The query `results` belongs to; replacing waits until it is the current one. */
  let searched = $state("");
  let error = $state("");
  let input: HTMLInputElement;

  const query = $derived({ text: search.text, matchCase: search.matchCase, wholeWord: search.wholeWord });
  const current = $derived(searched === JSON.stringify(query));
  const total = $derived(results.reduce((n, r) => n + r.count, 0));
  const listed = $derived(results.reduce((n, r) => n + r.matches.length, 0));

  $effect(() => {
    void revision;
    const [r, q] = [root, query];
    let stale = false;
    const timer = setTimeout(async () => {
      try {
        const found = q.text ? await api.searchProject(r, q) : [];
        if (stale) return;
        results = found;
        error = "";
      } catch (e) {
        if (stale) return;
        results = [];
        error = String(e);
      }
      searched = JSON.stringify(q);
    }, DELAY_MS);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });

  export function focus() {
    input.focus();
    input.select();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    onClose();
  }

  const plural = (n: number, what: string) => `${n.toLocaleString()} ${what}${n === 1 ? "" : "s"}`;
  const matchCount = (n: number) => `${n.toLocaleString()} match${n === 1 ? "" : "es"}`;

  /** Shortens the default titles: "Chapter 2" to "Ch 2", "Scene 3" to "Sc 3". */
  const shorten = (title: string) => title.replace(/^(Ch)apter(?= \d)|^(Sc)ene(?= \d)/i, "$1$2");

  onMount(focus);
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="search" aria-label="Search project" onkeydown={onKeydown}>
  <header>
    <h2>Search project</h2>
    <button class="close" title="Close (Esc)" onclick={onClose}>✕</button>
  </header>

  <div class="form">
    <input
      bind:this={input}
      value={search.text}
      placeholder="Find in all scenes"
      aria-label="Find"
      spellcheck="false"
      oninput={(e) => onUpdate({ text: e.currentTarget.value })}
    />
    <input
      value={search.replacement}
      placeholder="Replace with"
      aria-label="Replace with"
      spellcheck="false"
      oninput={(e) => onUpdate({ replacement: e.currentTarget.value })}
    />
    <div class="options">
      <label>
        <input
          type="checkbox"
          checked={search.matchCase}
          onchange={(e) => onUpdate({ matchCase: e.currentTarget.checked })}
        />
        Match case
      </label>
      <label>
        <input
          type="checkbox"
          checked={search.wholeWord}
          onchange={(e) => onUpdate({ wholeWord: e.currentTarget.checked })}
        />
        Whole word
      </label>
    </div>
    <div class="actions">
      <button class="action" disabled={busy || !current || !total} onclick={() => onReplace(results)}>
        Replace all…
      </button>
      {#if undoLabel}
        <button class="action" title={undoLabel} disabled={busy} onclick={onUndo}>Undo replace</button>
      {/if}
    </div>
  </div>

  <p class="summary" role="status">
    {#if error}
      <span class="error">{error}</span>
    {:else if search.text && current}
      {total ? `${matchCount(total)} in ${plural(results.length, "scene")}` : "No matches"}
      {#if listed < total}
        (first {listed.toLocaleString()} listed)
      {/if}
    {/if}
  </p>

  <div class="results">
    {#each results as scene (scene.file)}
      {const title = $derived(titles[scene.file])}
      <div class="scene">
        <div class="scene-title">
          <span class="name" title={title && `${title.chapter} / ${title.scene}`}>
            {#if title}
              <span class="chapter">{shorten(title.chapter)}</span>
              <span class="separator">/</span>
            {/if}
            <span class="scene-name">{title ? shorten(title.scene) : scene.file}</span>
          </span>
          <span class="count">{scene.count.toLocaleString()}</span>
          <button
            class="replace"
            title="Replace all matches in this scene"
            disabled={busy || !current}
            onclick={() => onReplace([scene])}
          >
            replace
          </button>
        </div>
        {#each scene.matches as match (`${match.line}:${match.column}`)}
          <button class="match" onclick={() => onOpen(scene.file, match)}
            >{match.before}<mark>{match.text}</mark>{match.after}</button
          >
        {/each}
      </div>
    {/each}
  </div>
</section>

<style>
  .search {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    padding: 1rem 0.5rem 0;
    background: var(--bg-panel);
    border-right: 1px solid var(--border);
    font-size: 0.85rem;
  }

  header {
    display: flex;
    align-items: center;
    padding: 0 0.25rem 0.75rem 0.5rem;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
  }

  .close {
    color: var(--fg-muted);
    padding: 0.1rem 0.3rem;
    border-radius: 3px;
  }

  .close:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 10%, transparent);
  }

  .form {
    display: grid;
    gap: 0.4rem;
    padding: 0 0.5rem;
  }

  .form > input {
    width: 100%;
    padding: 0.35rem 0.45rem;
    color: var(--fg);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 4px;
    font: inherit;
  }

  .form > input:focus {
    outline: none;
    border-color: var(--accent);
  }

  .options,
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 0.9rem;
  }

  .options label {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    cursor: pointer;
  }

  .options input {
    margin: 0;
    accent-color: var(--accent);
  }

  .actions {
    gap: 0.4rem;
  }

  .action {
    padding: 0.25rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--bg);
  }

  button:disabled {
    opacity: 0.5;
  }

  .summary {
    min-height: 1.2em;
    margin: 0.6rem 0.5rem;
    color: var(--fg-muted);
    font-size: 0.75rem;
  }

  .error {
    color: #c0392b;
  }

  .results {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding-bottom: 1rem;
  }

  .scene + .scene {
    margin-top: 0.7rem;
  }

  .scene-title {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    padding: 0.15rem 0.5rem;
    font-weight: 600;
  }

  .name {
    display: flex;
    flex: 1;
    gap: 0.3rem;
    min-width: 0;
    white-space: nowrap;
  }

  .chapter,
  .scene-name {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .chapter,
  .separator {
    color: var(--fg-muted);
    font-weight: 400;
  }

  /* A long chapter title gives way first, so the scene stays readable. */
  .scene-name {
    flex-shrink: 0;
    max-width: 60%;
  }

  .count,
  .replace {
    color: var(--fg-muted);
    font-size: 0.75rem;
    font-weight: 400;
  }

  .replace {
    padding: 0 0.25rem;
    border-radius: 3px;
  }

  .replace:hover:not(:disabled) {
    color: var(--accent);
    background: color-mix(in srgb, var(--fg) 8%, transparent);
  }

  .match {
    display: -webkit-box;
    width: 100%;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    padding: 0.25rem 0.5rem;
    text-align: left;
    line-height: 1.4;
    overflow-wrap: anywhere;
    border-radius: 4px;
  }

  .match:hover,
  .match:focus-visible {
    background: color-mix(in srgb, var(--fg) 7%, transparent);
  }

  mark {
    color: inherit;
    background: color-mix(in srgb, var(--accent) 35%, transparent);
    border-radius: 2px;
  }
</style>
