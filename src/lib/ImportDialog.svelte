<script lang="ts">
  import { onMount } from "svelte";
  import type { ImportPreview, ImportSplit } from "./api.ts";

  let {
    source,
    preview,
    busy,
    onSplit,
    onImport,
    onCancel,
  }: {
    /** Path of the file or folder being imported. */
    source: string;
    preview: ImportPreview;
    busy: boolean;
    /** Called to divide the source differently; the parent updates the preview. */
    onSplit: (split: ImportSplit) => void;
    /** Called with the project title; the parent picks the folder and imports. */
    onImport: (title: string) => void;
    onCancel: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let title = $state(preview.title);
  let panel: HTMLDivElement;

  const fileName = $derived(source.split(/[\\/]/).pop() ?? source);
  const chapterCount = $derived(preview.chapters.filter((c) => !c.divider).length);
  const sceneCount = $derived(preview.chapters.reduce((n, c) => n + c.scenes, 0));
  const split = $derived(preview.split);
  /** Whether chapters have headings one level below theirs. */
  const subheadings = $derived(split.chapters > 0 && (preview.headings[split.chapters] ?? 0) > 0);
  const dividerCount = $derived(preview.chapters.length - chapterCount);

  function splitChapters(chapters: number) {
    onSplit({ chapters, scenes: chapters > 0 ? "breaks" : "none" });
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && !busy) {
      e.preventDefault();
      onCancel();
    }
  }

  onMount(() => panel.querySelector("input")?.select());
</script>

<svelte:window onkeydown={onKeydown} />

<div class="backdrop">
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="import-title" bind:this={panel}>
    <header>
      <h2 id="import-title">Import manuscript</h2>
      <span class="file" title={source}>{fileName}</span>
    </header>

    <label class="field">
      Project title
      <input bind:value={title} disabled={busy} />
    </label>

    <div class="split">
      {#if !preview.folder}
        <label>
          Chapters start at
          <select value={split.chapters} disabled={busy} onchange={(e) => splitChapters(Number(e.currentTarget.value))}>
            <option value={0}>--- breaks</option>
            {#each preview.headings as count, i (i)}
              {#if count || split.chapters === i + 1}
                <option value={i + 1}>{"#".repeat(i + 1)} headings ({count})</option>
              {/if}
            {/each}
          </select>
        </label>
      {/if}
      <label>
        New scenes start at
        <select
          value={split.scenes}
          disabled={busy}
          onchange={(e) => onSplit({ ...split, scenes: e.currentTarget.value as ImportSplit["scenes"] })}
        >
          <option value="none">{preview.folder ? "each file only" : "each chapter only"}</option>
          <option value="breaks">{split.chapters > 0 || preview.folder ? "***, --- or # breaks" : "*** or # breaks"}</option>
          {#if subheadings || split.scenes === "headings"}
            <option value="headings">{"#".repeat(split.chapters + 1)} headings</option>
          {/if}
        </select>
      </label>
    </div>

    <p class="summary">
      {chapterCount} chapter{chapterCount === 1 ? "" : "s"}{#if dividerCount}, plus {dividerCount} heading-only
        divider{dividerCount === 1 ? "" : "s"}{/if}
      · {sceneCount} scene{sceneCount === 1 ? "" : "s"} · {preview.sourceWords.toLocaleString()} words, all accounted for
    </p>
    <ul class="notes">
      {#if preview.folder}
        <li>Each file becomes a chapter, and each folder a chapter with its files as scenes. Your files are not changed.</li>
      {:else}
        <li>Your original file is not changed.</li>
      {/if}
      {#if preview.otherFiles}
        <li class="warn">
          {preview.otherFiles} other file{preview.otherFiles === 1 ? "" : "s"} (not markdown) will not be copied.
        </li>
      {/if}
      {#if preview.frontMatter}
        <li>Front matter is kept in <code>.talcum/import/front-matter.yml</code>.</li>
      {/if}
      {#if preview.skippedEmpty}
        <li>{preview.skippedEmpty} empty section{preview.skippedEmpty === 1 ? "" : "s"} (e.g. doubled <code>---</code>) skipped.</li>
      {/if}
      {#if preview.embeds}
        <li class="warn">
          {preview.embeds} embed{preview.embeds === 1 ? "" : "s"} (<code>![[…]]</code>) found; attached files are not copied.
        </li>
      {/if}
    </ul>

    <ol class="chapters">
      {#each preview.chapters as chapter, i (i)}
        <li class={{ divider: chapter.divider }}>
          <span class="title">{chapter.title}</span>
          <span class="excerpt">{chapter.divider ? "divider (empty chapter)" : chapter.excerpt}</span>
          <span class="words">{chapter.scenes > 1 ? `${chapter.scenes} scenes · ` : ""}{chapter.words.toLocaleString()}</span>
        </li>
      {/each}
    </ol>

    <footer>
      <button onclick={onCancel} disabled={busy}>Cancel</button>
      <button class="primary" onclick={() => onImport(title.trim() || preview.title)} disabled={busy}>
        {busy ? "Importing…" : "Choose folder and import…"}
      </button>
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.25);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    width: min(40rem, 92vw);
    max-height: 88vh;
    padding: 1rem 1.1rem;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 0.2);
    font-size: 0.85rem;
  }

  header {
    display: flex;
    align-items: baseline;
    gap: 0.75rem;
  }

  h2 {
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
  }

  .file {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-muted);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    color: var(--fg-muted);
  }

  input {
    color: var(--fg);
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.3rem 0.4rem;
  }

  input:focus {
    outline: none;
    border-color: var(--accent);
  }

  .split {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem 1.2rem;
    color: var(--fg-muted);
  }

  .split label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  select {
    color: var(--fg);
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.3rem 0.4rem;
    font: inherit;
  }

  .summary {
    margin: 0;
    font-weight: 600;
  }

  .notes {
    margin: -0.3rem 0 0;
    padding-left: 1.1rem;
    color: var(--fg-muted);
  }

  .notes .warn {
    color: var(--accent);
  }

  code {
    font-family: var(--font-mono);
    font-size: 0.9em;
  }

  .chapters {
    flex: 1;
    min-height: 6rem;
    overflow-y: auto;
    margin: 0;
    padding: 0.3rem 0;
    list-style: none;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--bg-panel);
    font-variant-numeric: tabular-nums;
  }

  .chapters li {
    display: grid;
    grid-template-columns: 7.5rem 1fr auto;
    gap: 0.75rem;
    padding: 0.15rem 0.6rem;
  }

  .chapters .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chapters .excerpt {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-muted);
    font-family: var(--font-prose);
  }

  .chapters .divider .title {
    font-weight: 600;
  }

  .chapters .divider .excerpt {
    font-family: inherit;
    font-style: italic;
  }

  .words {
    color: var(--fg-muted);
  }

  footer {
    display: flex;
    justify-content: flex-end;
    gap: 0.4rem;
  }

  footer button {
    padding: 0.3rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: 4px;
  }

  footer button:disabled {
    opacity: 0.6;
    cursor: default;
  }

  footer .primary {
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
