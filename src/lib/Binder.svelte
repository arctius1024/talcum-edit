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
    onDropChapter,
    onDropScene,
    onDeleteChapter,
    onDeleteScene,
    onOpenProject,
    onImport,
    onImportFolder,
    onExport,
    onCloseProject,
    onSearch,
    onShowCorkboard,
    onShowOutline,
    onShowNotes,
    onShowTrash,
    onShowBackups,
    onShowShortcuts,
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
    /** Moves chapter `from` to sit before chapter `to` (indices before the move; `to` may equal the count). */
    onDropChapter: (from: number, to: number) => void;
    /** Moves a scene to sit before scene `toSi` of chapter `toCi` (indices before the move; `toSi` may equal the count). */
    onDropScene: (fromCi: number, fromSi: number, toCi: number, toSi: number) => void;
    onDeleteChapter: (ci: number) => void;
    onDeleteScene: (ci: number, si: number) => void;
    onOpenProject: () => void;
    onImport: () => void;
    onImportFolder: () => void;
    onExport: () => void;
    onCloseProject: () => void;
    onSearch: () => void;
    onShowCorkboard: () => void;
    onShowOutline: () => void;
    onShowNotes: () => void;
    onShowTrash: () => void;
    onShowBackups: () => void;
    onShowShortcuts: () => void;
  } = $props();

  let menuOpen = $state(false);
  let menu = $state<HTMLElement>();
  /** Viewport position of the open menu; fixed so the binder's scrolling doesn't clip it. */
  let menuAt = $state({ top: 0, left: 0 });

  function toggleMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menuAt = { top: r.bottom + 4, left: r.left };
    menuOpen = !menuOpen;
  }

  /** Closes the project menu, then runs `action`. */
  function choose(action: () => void) {
    menuOpen = false;
    action();
  }

  function onWindowPointerdown(e: PointerEvent) {
    if (menuOpen && !menu?.contains(e.target as Node)) menuOpen = false;
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (menuOpen && e.key === "Escape") menuOpen = false;
  }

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

  // ---- Drag and drop --------------------------------------------------------

  type Drag = { kind: "scene"; ci: number; si: number } | { kind: "chapter"; ci: number };
  /** An insertion point: before scene `si` of chapter `ci`, or before chapter `ci`. */
  type Drop = Drag;

  let drag = $state<Drag | null>(null);
  let drop = $state<Drop | null>(null);
  let nav: HTMLElement;

  function startDrag(e: DragEvent, d: Drag) {
    e.stopPropagation(); // a scene's dragstart would otherwise also start its chapter's
    drag = d;
    if (e.dataTransfer) {
      e.dataTransfer.setData("text/plain", ""); // WebKit won't start a drag without data
      e.dataTransfer.effectAllowed = "move";
    }
  }

  function endDrag() {
    drag = null;
    drop = null;
  }

  /** Whether the pointer is in the lower half of the element handling the event. */
  function lowerHalf(e: DragEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return e.clientY > r.top + r.height / 2;
  }

  function isNoop(d: Drag, t: Drop) {
    if (d.kind === "scene" && t.kind === "scene") {
      return t.ci === d.ci && (t.si === d.si || t.si === d.si + 1);
    }
    return d.kind !== t.kind || t.ci === d.ci || t.ci === d.ci + 1;
  }

  /** Accepts the drag over the current element, marking `target` unless dropping there changes nothing. */
  function offer(e: DragEvent, target: Drop) {
    if (!drag || drag.kind !== target.kind) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    drop = isNoop(drag, target) ? null : target;
  }

  /** Chapter drags drop before/after the chapter; scene drags onto its header drop first in it. */
  function chapterDragover(e: DragEvent, ci: number) {
    if (drag?.kind === "chapter") offer(e, { kind: "chapter", ci: lowerHalf(e) ? ci + 1 : ci });
    else if ((e.target as Element).closest(".chapter-row")) offer(e, { kind: "scene", ci, si: 0 });
  }

  function onDrop(e: DragEvent) {
    e.preventDefault();
    const d = drag;
    const t = drop;
    endDrag();
    if (d?.kind === "scene" && t?.kind === "scene") onDropScene(d.ci, d.si, t.ci, t.si);
    else if (d?.kind === "chapter" && t?.kind === "chapter") onDropChapter(d.ci, t.ci);
  }

  function onDragleave(e: DragEvent) {
    if (!nav.contains(e.relatedTarget as Node | null)) drop = null;
  }

  const sceneDropAt = (ci: number, si: number) => drop?.kind === "scene" && drop.ci === ci && drop.si === si;
  const chapterDropAt = (ci: number) => drop?.kind === "chapter" && drop.ci === ci;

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

<svelte:window onpointerdown={onWindowPointerdown} onkeydown={onWindowKeydown} />

<nav class="binder" bind:this={nav} ondrop={onDrop} ondragleave={onDragleave}>
  <header>
    {#if editingId === "project"}
      {@render renamer(onRenameProject)}
    {:else}
      <h1 ondblclick={() => startRename("project", manifest.title)} title="Double-click to rename">
        {manifest.title}
      </h1>
    {/if}
    <div class="menu" bind:this={menu}>
      <button
        class="menu-toggle"
        title="Project menu"
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        onclick={toggleMenu}
      >
        ⋯
      </button>
      {#if menuOpen}
        <div class="menu-items" role="menu" style:top="{menuAt.top}px" style:left="{menuAt.left}px">
          <button role="menuitem" onclick={() => choose(onOpenProject)}>Open project… <kbd>Ctrl+O</kbd></button>
          <button role="menuitem" onclick={() => choose(onImport)}>
            Import markdown file… <kbd>Ctrl+Shift+O</kbd>
          </button>
          <button role="menuitem" onclick={() => choose(onImportFolder)}>Import markdown folder…</button>
          <button role="menuitem" onclick={() => choose(onExport)}>Export manuscript… <kbd>Ctrl+Shift+E</kbd></button>
          <button role="menuitem" onclick={() => choose(onSearch)}>Search project… <kbd>Ctrl+Alt+F</kbd></button>
          <button role="menuitem" onclick={() => choose(onShowCorkboard)}>Corkboard <kbd>Ctrl+Alt+B</kbd></button>
          <button role="menuitem" onclick={() => choose(onShowOutline)}>Outline <kbd>Ctrl+Alt+O</kbd></button>
          <button role="menuitem" onclick={() => choose(onShowNotes)}>Notes <kbd>Ctrl+Alt+N</kbd></button>
          <button role="menuitem" onclick={() => choose(onShowTrash)}>Trash…</button>
          <button role="menuitem" onclick={() => choose(onShowBackups)}>Backups…</button>
          <button role="menuitem" onclick={() => choose(onCloseProject)}>
            Close project <kbd>Ctrl+Shift+W</kbd>
          </button>
          <button role="menuitem" onclick={() => choose(onShowShortcuts)}>Keyboard shortcuts <kbd>F1</kbd></button>
        </div>
      {/if}
    </div>
  </header>

  <ol class="chapters">
    {#each manifest.chapters as chapter, ci (chapter.id)}
      <li
        class={[
          "chapter",
          {
            dragging: drag?.kind === "chapter" && drag.ci === ci,
            "drop-before": chapterDropAt(ci),
            "drop-after": ci === manifest.chapters.length - 1 && chapterDropAt(ci + 1),
          },
        ]}
        draggable={editingId === null}
        ondragstart={(e) => startDrag(e, { kind: "chapter", ci })}
        ondragend={endDrag}
        ondragover={(e) => chapterDragover(e, ci)}
      >
        <div class={["row chapter-row", { "drop-after": chapter.scenes.length === 0 && sceneDropAt(ci, 0) }]}>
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
            <li
              class={{ dragging: drag?.kind === "scene" && drag.ci === ci && drag.si === si }}
              draggable={editingId === null}
              ondragstart={(e) => startDrag(e, { kind: "scene", ci, si })}
              ondragend={endDrag}
              ondragover={(e) => offer(e, { kind: "scene", ci, si: lowerHalf(e) ? si + 1 : si })}
            >
              <div
                class={[
                  "row scene-row",
                  {
                    active: scene.id === activeId,
                    "drop-before": sceneDropAt(ci, si),
                    "drop-after": si === chapter.scenes.length - 1 && sceneDropAt(ci, si + 1),
                  },
                ]}
              >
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
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0 0.25rem 0.75rem 0.5rem;
  }

  header h1 {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .menu {
    position: relative;
  }

  .menu-toggle {
    padding: 0 0.35rem;
    border-radius: 3px;
    color: var(--fg-muted);
    font-size: 1rem;
    line-height: 1.4;
  }

  .menu-toggle:hover,
  .menu-toggle[aria-expanded="true"] {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 8%, transparent);
  }

  .menu-items {
    position: fixed;
    z-index: 10;
    display: flex;
    flex-direction: column;
    min-width: 15rem;
    padding: 0.25rem;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 6px;
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.15);
  }

  .menu-items button {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.35rem 0.5rem;
    border-radius: 4px;
    text-align: left;
    white-space: nowrap;
  }

  .menu-items button:hover {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }

  kbd {
    font: inherit;
    font-size: 0.75rem;
    color: var(--fg-muted);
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

  .dragging {
    opacity: 0.4;
  }

  .drop-before {
    box-shadow: inset 0 2px 0 var(--accent);
  }

  .drop-after {
    box-shadow: inset 0 -2px 0 var(--accent);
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
