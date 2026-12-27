<script lang="ts">
  import { shortcutText } from "./platform.ts";
  import { onDestroy } from "svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { EditorState } from "@codemirror/state";
  import { EditorView } from "@codemirror/view";
  import { MergeView } from "@codemirror/merge";
  import * as api from "./api.ts";
  import { KIND_LABELS, formatTime } from "./snapshots.ts";

  let {
    root,
    file,
    sceneTitle,
    current,
    revision,
    onRestore,
    onClose,
  }: {
    root: string;
    file: string;
    sceneTitle: string;
    /** The scene's current text. */
    current: string;
    /** Bumped when a snapshot is taken elsewhere, to reload the list. */
    revision: number;
    /** Replaces the scene's text (taking a `restore` snapshot first). */
    onRestore: (text: string) => Promise<void>;
    onClose: () => void;
  } = $props();

  let snapshots = $state<api.Snapshot[]>([]);
  let selectedId = $state<string | null>(null);
  /** The selected snapshot's text, once read. */
  let selectedText = $state<string | null>(null);
  let label = $state("");
  let error = $state("");
  let busy = $state(false);
  /** The right-hand side differs from the current text (per-change reverts were used). */
  let edited = $state(false);
  let host = $state<HTMLDivElement>();
  let merge: MergeView | undefined;

  const selected = $derived(snapshots.find((s) => s.id === selectedId) ?? null);

  const theme = EditorView.theme({
    "&": { backgroundColor: "var(--bg)", color: "var(--fg)" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "var(--font-prose)", lineHeight: "1.6" },
    ".cm-content": { fontSize: "calc(var(--editor-font-size) * 0.85)", padding: "0.8rem 1rem 2rem" },
    ".cm-cursor": { borderLeftColor: "var(--accent)" },
    ".cm-gutters": { backgroundColor: "var(--bg)", border: "none" },
    "&.cm-merge-a .cm-changedLine": { backgroundColor: "var(--diff-del-line)" },
    "&.cm-merge-b .cm-changedLine": { backgroundColor: "var(--diff-ins-line)" },
    "&.cm-merge-a .cm-changedText": { background: "var(--diff-del)", borderRadius: "2px" },
    "&.cm-merge-b .cm-changedText": { background: "var(--diff-ins)", borderRadius: "2px" },
    ".cm-collapsedLines": {
      color: "var(--fg-muted)",
      background: "var(--bg-panel)",
      fontFamily: "var(--font-ui)",
      fontSize: "0.75rem",
    },
  });

  const sideExtensions = [EditorView.lineWrapping, EditorState.readOnly.of(true), theme];

  async function reload() {
    try {
      snapshots = await api.listSnapshots(root, file);
      error = "";
      if (!snapshots.some((s) => s.id === selectedId)) select(snapshots[0]?.id ?? null);
    } catch (e) {
      error = String(e);
    }
  }

  async function select(id: string | null) {
    selectedId = id;
    selectedText = null;
    if (!id) return;
    try {
      const text = await api.readSnapshot(root, file, id);
      if (selectedId === id) selectedText = text;
    } catch (e) {
      error = String(e);
    }
  }

  function revertControl() {
    const button = document.createElement("button");
    button.textContent = "⇝";
    button.title = "Use the snapshot's version of this passage";
    return button;
  }

  // Rebuilt whenever the snapshot or the current text changes.
  $effect(() => {
    const a = selectedText;
    const b = current;
    merge?.destroy();
    merge = undefined;
    edited = false;
    if (a === null || !host) return;
    merge = new MergeView({
      a: { doc: a, extensions: sideExtensions },
      b: {
        doc: b,
        extensions: [
          sideExtensions,
          EditorView.updateListener.of((u) => {
            if (u.docChanged) edited = u.state.doc.toString() !== current;
          }),
        ],
      },
      parent: host,
      revertControls: "a-to-b",
      renderRevertControl: revertControl,
      collapseUnchanged: { margin: 2, minSize: 6 },
    });
  });

  $effect(() => {
    void revision;
    reload();
  });

  onDestroy(() => merge?.destroy());

  async function take() {
    busy = true;
    try {
      const snapshot = await api.takeSnapshot(root, file, current, "manual", label);
      label = "";
      await reload();
      if (snapshot) await select(snapshot.id);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function restore(text: string) {
    busy = true;
    try {
      await onRestore(text);
      await reload();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function trash() {
    if (!selected) return;
    const name = selected.label || formatTime(selected.created);
    if (!(await ask(`Move the snapshot “${name}” to the project trash?`, { kind: "warning" }))) return;
    try {
      await api.trashSnapshot(root, file, selected.id);
      await reload();
    } catch (e) {
      error = String(e);
    }
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="snapshots-title">
    <header>
      <h2 id="snapshots-title">Snapshots · {sceneTitle}</h2>
      <button class="close" title="Close (Esc)" onclick={onClose}>✕</button>
    </header>

    <div class="body">
      <div class="side">
        <form
          class="take"
          onsubmit={(e) => {
            e.preventDefault();
            take();
          }}
        >
          <input bind:value={label} placeholder="Label (optional)" aria-label="Snapshot label" />
          <button type="submit" disabled={busy} title={shortcutText("Snapshot the current text (Ctrl+Alt+S)")}>Take snapshot</button>
        </form>
        <ul class="list">
          {#each snapshots as s (s.id)}
            <li>
              <button class={{ selected: s.id === selectedId }} onclick={() => select(s.id)}>
                <span class="when">{formatTime(s.created)}</span>
                <span class="what">{s.label || KIND_LABELS[s.kind]}</span>
                <span class="meta">
                  {#if s.label}{KIND_LABELS[s.kind]} · {/if}{s.words.toLocaleString()} words
                </span>
              </button>
            </li>
          {:else}
            <li class="none">
              No snapshots yet. Talcum takes one automatically before the first edit of a session and before
              large deletions.
            </li>
          {/each}
        </ul>
      </div>

      <div class="compare">
        {#if selected}
          <div class="labels">
            <span>Snapshot · {formatTime(selected.created)}</span>
            <span>Current text</span>
          </div>
        {/if}
        <div class="merge" bind:this={host}></div>
        {#if selected && selectedText === current}
          <p class="same">This snapshot matches the current text.</p>
        {/if}
      </div>
    </div>

    <footer>
      {#if error}<span class="error">{error}</span>{/if}
      <span class="spacer"></span>
      <button disabled={!selected || busy} onclick={trash}>Delete snapshot</button>
      <button
        disabled={!edited || busy}
        title="Keep the passages reverted with ⇝ and save them to the scene"
        onclick={() => merge && restore(merge.b.state.doc.toString())}
      >
        Apply reverted passages
      </button>
      <button
        class="primary"
        disabled={selectedText === null || selectedText === current || busy}
        title="Replace the whole scene with this snapshot (the current text is snapshotted first)"
        onclick={() => selectedText !== null && restore(selectedText)}
      >
        Restore snapshot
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
    width: min(76rem, 94vw);
    height: 88vh;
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
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
    grid-template-columns: 16rem 1fr;
    gap: 0.9rem;
  }

  .side {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
  }

  .take {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  input {
    color: var(--fg);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.3rem 0.4rem;
  }

  input:focus {
    outline: none;
    border-color: var(--accent);
  }

  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--border);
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

  .when {
    font-variant-numeric: tabular-nums;
  }

  .what {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta,
  .none,
  .labels,
  .same {
    color: var(--fg-muted);
    font-size: 0.75rem;
  }

  .none {
    padding: 0.6rem 0.2rem;
    line-height: 1.5;
  }

  .compare {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    gap: 0.3rem;
  }

  .labels {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1.6em;
  }

  .merge {
    flex: 1;
    min-height: 0;
    border: 1px solid var(--border);
    border-radius: 4px;
    overflow: hidden;
  }

  .merge :global(.cm-mergeView) {
    height: 100%;
  }

  .merge :global(.cm-merge-revert) {
    background: var(--bg-panel);
  }

  .merge :global(.cm-merge-revert button) {
    color: var(--accent);
    font-size: 1.1rem;
    line-height: 1;
    padding: 0.1rem 0;
  }

  .same {
    margin: 0;
  }

  footer button {
    padding: 0.35rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--bg-panel);
  }

  footer button:hover:not(:disabled) {
    border-color: var(--accent);
  }

  footer button:disabled {
    opacity: 0.5;
  }

  footer .primary:not(:disabled) {
    color: var(--bg);
    background: var(--accent);
    border-color: var(--accent);
  }

  .take button {
    padding: 0.3rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--bg-panel);
  }

  .take button:hover:not(:disabled) {
    border-color: var(--accent);
  }

  .spacer {
    flex: 1;
  }

  .error {
    color: #c0392b;
  }
</style>
