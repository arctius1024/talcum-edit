<script lang="ts">
  import * as api from "./api.ts";
  import { formatSize } from "./backups.ts";
  import { formatTime } from "./snapshots.ts";

  let {
    root,
    sceneTitles,
    onRestore,
    onClose,
  }: {
    root: string;
    /** Titles of the manifest's scenes by file, to name versions and snapshots. */
    sceneTitles: Record<string, string>;
    /** Moves the item back into the manuscript or the notes. */
    onRestore: (item: api.TrashItem) => Promise<void>;
    onClose: () => void;
  } = $props();

  let trash = $state<api.Trash | null>(null);
  let selectedName = $state<string | null>(null);
  let preview = $state<string | null>(null);
  let error = $state("");
  let busy = $state(false);

  const selected = $derived(trash?.items.find((i) => i.name === selectedName) ?? null);

  /** The scene an item came from: its title then, or its title now. */
  function sourceTitle(item: api.TrashItem) {
    return item.origin?.scene.title ?? (item.sceneFile ? sceneTitles[item.sceneFile] : undefined);
  }

  function title(item: api.TrashItem) {
    const source = sourceTitle(item);
    switch (item.kind) {
      case "scene":
        return source ?? "Untitled scene";
      case "version":
        return `${source ?? "Deleted scene"} · ${item.label === "disk" ? "disk version" : item.label === "mine" ? "your version" : item.label}`;
      case "snapshot":
        return `${source ?? "Deleted scene"} · snapshot`;
      case "note":
        return item.label;
      default:
        return item.name;
    }
  }

  function detail(item: api.TrashItem) {
    const parts = [];
    if (item.kind === "scene") parts.push(item.origin ? `from ${item.origin.chapterTitle}` : "scene");
    if (item.kind === "version") parts.push("set aside resolving a conflict");
    if (item.kind === "note") parts.push(`note from ${noteFolder(item)}`);
    parts.push(`${item.words.toLocaleString()} words`);
    return parts.join(" · ");
  }

  /** `notes/Characters/Mara.md` → `Characters`; notes outside any folder come from "Notes". */
  const noteFolder = (item: api.TrashItem) => item.note?.split("/").slice(1, -1).join("/") || "Notes";

  function restoreLabel(item: api.TrashItem) {
    if (item.kind === "note") return `Restore to “${noteFolder(item)}”`;
    return item.kind === "scene" && item.origin ? `Restore to “${item.origin.chapterTitle}”` : "Restore as new scene";
  }

  async function reload() {
    try {
      trash = await api.listTrash(root);
      error = "";
      if (!trash.items.some((i) => i.name === selectedName)) select(trash.items[0]?.name ?? null);
    } catch (e) {
      error = String(e);
    }
  }

  async function select(name: string | null) {
    selectedName = name;
    preview = null;
    if (!name) return;
    try {
      const text = await api.readTrash(root, name);
      if (selectedName === name) preview = text;
    } catch (e) {
      error = String(e);
    }
  }

  async function restore() {
    if (!selected) return;
    busy = true;
    try {
      await onRestore(selected);
      await reload();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  }

  $effect(() => {
    void root;
    reload();
  });
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="trash-title">
    <header>
      <h2 id="trash-title">Trash</h2>
      <button class="close" title="Close (Esc)" onclick={onClose}>✕</button>
    </header>

    <div class="body">
      <ul class="list">
        {#each trash?.items ?? [] as item (item.name)}
          <li>
            <button class={{ selected: item.name === selectedName }} onclick={() => select(item.name)}>
              <span class="what">{title(item)}</span>
              <span class="meta">{detail(item)}</span>
              <span class="meta">{item.trashed ? formatTime(item.trashed * 1000) : item.name}</span>
            </button>
          </li>
        {:else}
          <li class="none">{trash ? "The trash is empty." : "Loading…"}</li>
        {/each}
      </ul>
      <div class="preview">
        {#if preview !== null}
          {#if preview.trim()}{preview}{:else}<span class="none">(empty)</span>{/if}
        {/if}
      </div>
    </div>

    <footer>
      {#if error}
        <span class="error">{error}</span>
      {:else if trash}
        <span class="where" title="Talcum never deletes anything in the trash; empty the folder yourself if you need the space.">
          {trash.items.length} item{trash.items.length === 1 ? "" : "s"} · {formatSize(trash.bytes)} · {trash.path}
        </span>
      {/if}
      <span class="spacer"></span>
      <button class="primary" disabled={!selected || busy} onclick={restore}>
        {selected ? restoreLabel(selected) : "Restore"}
      </button>
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.25);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    width: min(60rem, 94vw);
    height: 80vh;
    padding: 1rem 1.1rem;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 0.2);
    font-size: 0.85rem;
  }

  header,
  footer {
    display: flex;
    align-items: center;
    gap: 0.5rem;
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

  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 18rem 1fr;
    gap: 0.9rem;
  }

  .list {
    min-height: 0;
    overflow-y: auto;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .list button {
    display: grid;
    width: 100%;
    gap: 0.1rem;
    padding: 0.45rem 0.5rem;
    text-align: left;
    border-radius: 4px;
  }

  .list button:hover {
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .list button.selected {
    background: var(--selection);
  }

  .what {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta,
  .none,
  .where {
    color: var(--fg-muted);
    font-size: 0.75rem;
  }

  .none {
    padding: 0.6rem 0.2rem;
  }

  .preview {
    min-height: 0;
    overflow-y: auto;
    padding: 0.8rem 1rem;
    border: 1px solid var(--border);
    border-radius: 4px;
    white-space: pre-wrap;
    font-family: var(--font-prose);
    font-size: calc(var(--editor-font-size) * 0.85);
    line-height: 1.6;
  }

  .where {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  footer button {
    flex-shrink: 0;
    padding: 0.35rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--bg-panel);
  }

  footer button:disabled {
    opacity: 0.5;
  }

  footer .primary:not(:disabled) {
    color: var(--bg);
    background: var(--accent);
    border-color: var(--accent);
  }

  .spacer {
    flex: 1;
  }

  .error {
    color: #c0392b;
  }
</style>
