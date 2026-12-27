<script module lang="ts">
  /** `corkboard` lays scenes out as cards, `outline` as rows. */
  export type PlanView = "corkboard" | "outline";
</script>

<script lang="ts">
  import { shortcutText } from "./platform.ts";
  import { onMount, tick } from "svelte";
  import { SCENE_STATUSES, type Manifest, type SceneMeta } from "./api.ts";

  let {
    view,
    manifest,
    activeId,
    counts,
    onView,
    onSelect,
    onOpen,
    onUpdate,
    onRenameChapter,
    onRenameScene,
    onDropScene,
    onAddScene,
    onAddChapter,
    onClose,
  }: {
    view: PlanView;
    manifest: Manifest;
    activeId: string | null;
    counts: Record<string, number>;
    onView: (view: PlanView) => void;
    /** Makes a scene the active one without leaving the planner. */
    onSelect: (sceneId: string) => void;
    /** Opens a scene in the editor. */
    onOpen: (sceneId: string) => void;
    onUpdate: (sceneId: string, patch: Partial<SceneMeta>) => void;
    onRenameChapter: (ci: number, title: string) => void;
    onRenameScene: (ci: number, si: number, title: string) => void;
    /** Moves a scene to sit before scene `toSi` of chapter `toCi` (indices before the move; `toSi` may equal the count). */
    onDropScene: (fromCi: number, fromSi: number, toCi: number, toSi: number) => void;
    /** Both resolve once the new scene is active. */
    onAddScene: (ci: number) => Promise<void>;
    onAddChapter: () => Promise<void>;
    onClose: () => void;
  } = $props();

  let host: HTMLElement;

  const chapterWords = (ci: number) =>
    manifest.chapters[ci].scenes.reduce((sum, s) => sum + (counts[s.file] ?? 0), 0);

  const activeItem = () => host.querySelector<HTMLElement>(".scene.active");

  // Takes the focus from the editor underneath, so stray typing can't reach it.
  onMount(() => (activeItem() ?? host).focus({ preventScroll: true }));

  $effect(() => {
    void [activeId, view];
    activeItem()?.scrollIntoView({ block: "nearest" });
  });

  /** Runs `add`, then puts the cursor in the new scene's synopsis. */
  async function addThenEdit(add: () => Promise<void>) {
    await add();
    await tick();
    activeItem()?.querySelector("textarea")?.focus();
  }

  // ---- Renaming ---------------------------------------------------------------

  /** Id of the chapter or scene being renamed. */
  let editingId = $state<string | null>(null);
  let draft = $state("");

  async function startRename(id: string, current: string) {
    editingId = id;
    draft = current;
    await tick();
    const input = host.querySelector<HTMLInputElement>("input.rename");
    input?.focus();
    input?.select();
  }

  function commitRename(apply: (title: string) => void) {
    if (editingId === null) return; // the blur after Enter or Escape
    const title = draft.trim();
    editingId = null;
    if (title) apply(title);
  }

  function renameKeys(e: KeyboardEvent, apply: (title: string) => void) {
    if (e.key === "Enter") commitRename(apply);
    else if (e.key === "Escape") editingId = null;
  }

  // ---- Drag and drop ------------------------------------------------------------

  let drag = $state<{ ci: number; si: number } | null>(null);
  /** Insertion point, and the scene and side to mark (none in an empty chapter). */
  let drop = $state<{ ci: number; si: number; sceneId: string | null; after: boolean } | null>(null);

  /** Only the heading starts a drag, so text in the synopsis can be selected with the mouse. */
  function startDrag(e: DragEvent, ci: number, si: number) {
    drag = { ci, si };
    if (!e.dataTransfer) return;
    e.dataTransfer.setData("text/plain", ""); // WebKit won't start a drag without data
    e.dataTransfer.effectAllowed = "move";
    const item = (e.currentTarget as HTMLElement).closest(".scene")!;
    const r = item.getBoundingClientRect();
    e.dataTransfer.setDragImage(item, e.clientX - r.left, e.clientY - r.top);
  }

  function endDrag() {
    drag = null;
    drop = null;
  }

  /** Marks where the dragged scene would land: beside the scene under the pointer, else at the chapter's end. */
  function onDragover(e: DragEvent, ci: number) {
    if (!drag) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    const { scenes } = manifest.chapters[ci];
    const item = (e.target as Element).closest<HTMLElement>(".scene");
    let index = scenes.length - 1;
    let after = true;
    if (item) {
      index = Number(item.dataset.index);
      const r = item.getBoundingClientRect();
      after = view === "corkboard" ? e.clientX > r.left + r.width / 2 : e.clientY > r.top + r.height / 2;
    }
    const si = after ? index + 1 : index;
    const stays = ci === drag.ci && (si === drag.si || si === drag.si + 1);
    drop = stays ? null : { ci, si, sceneId: scenes[index]?.id ?? null, after };
  }

  function onDrop(e: DragEvent) {
    if (!drag) return;
    e.preventDefault();
    const from = drag;
    const to = drop;
    endDrag();
    if (to) onDropScene(from.ci, from.si, to.ci, to.si);
  }

  function onDragleave(e: DragEvent) {
    if (!host.contains(e.relatedTarget as Node | null)) drop = null;
  }
</script>

{#snippet renamer(apply: (title: string) => void)}
  <input
    class="rename"
    aria-label="Title"
    bind:value={draft}
    onkeydown={(e) => renameKeys(e, apply)}
    onblur={() => commitRename(apply)}
  />
{/snippet}

<section
  class={["planner", view]}
  aria-label={view === "corkboard" ? "Corkboard" : "Outline"}
  tabindex="-1"
  bind:this={host}
>
  <header class="bar">
    <div class="views">
      <button aria-pressed={view === "corkboard"} title={shortcutText("Corkboard (Ctrl+Alt+B)")} onclick={() => onView("corkboard")}>
        Corkboard
      </button>
      <button aria-pressed={view === "outline"} title={shortcutText("Outline (Ctrl+Alt+O)")} onclick={() => onView("outline")}>
        Outline
      </button>
    </div>
    <button class="quiet" title="Back to the editor" aria-label="Back to the editor" onclick={onClose}>✕</button>
  </header>

  {#each manifest.chapters as chapter, ci (chapter.id)}
    <div
      class={["chapter", { "drop-empty": drop?.ci === ci && drop.sceneId === null }]}
      role="group"
      aria-label={chapter.title}
      ondragover={(e) => onDragover(e, ci)}
      ondragleave={onDragleave}
      ondrop={onDrop}
    >
      <div class="chapter-head">
        {#if editingId === chapter.id}
          {@render renamer((t) => onRenameChapter(ci, t))}
        {:else}
          <h2 title="Double-click to rename" ondblclick={() => startRename(chapter.id, chapter.title)}>
            {chapter.title}
          </h2>
        {/if}
        <span class="muted">{chapterWords(ci).toLocaleString()} words</span>
      </div>

      <ol>
        {#each chapter.scenes as scene, si (scene.id)}
          <li
            class={[
              "scene",
              {
                active: scene.id === activeId,
                dragging: drag?.ci === ci && drag.si === si,
                "drop-before": drop?.sceneId === scene.id && !drop.after,
                "drop-after": drop?.sceneId === scene.id && drop.after,
              },
            ]}
            data-index={si}
            tabindex="-1"
            onfocusin={() => onSelect(scene.id)}
          >
            <div
              class="head"
              role="group"
              aria-label={scene.title}
              draggable={editingId === null}
              ondragstart={(e) => startDrag(e, ci, si)}
              ondragend={endDrag}
            >
              <span class={["status", scene.status]} title={scene.status}></span>
              {#if editingId === scene.id}
                {@render renamer((t) => onRenameScene(ci, si, t))}
              {:else}
                <h3 title={`${scene.title}\nDrag to move, double-click to rename`} ondblclick={() => startRename(scene.id, scene.title)}>
                  {scene.title}
                </h3>
              {/if}
              <button class="open" title="Open in the editor" onclick={() => onOpen(scene.id)}>Open</button>
            </div>

            <textarea
              rows="2"
              aria-label={`Synopsis of ${scene.title}`}
              placeholder="What happens in this scene?"
              value={scene.synopsis}
              oninput={(e) => onUpdate(scene.id, { synopsis: e.currentTarget.value })}
            ></textarea>

            <div class="meta">
              <select
                aria-label={`Status of ${scene.title}`}
                value={scene.status}
                onchange={(e) => onUpdate(scene.id, { status: e.currentTarget.value as SceneMeta["status"] })}
              >
                {#each SCENE_STATUSES as status (status)}
                  <option value={status}>{status[0].toUpperCase() + status.slice(1)}</option>
                {/each}
              </select>
              <span class="labels" title={[scene.pov, ...scene.tags].filter(Boolean).join(" · ")}>
                {[scene.pov, ...scene.tags].filter(Boolean).join(" · ")}
              </span>
              <span class="words">{(counts[scene.file] ?? 0).toLocaleString()}</span>
            </div>
          </li>
        {/each}
      </ol>
      <button class="quiet add" onclick={() => addThenEdit(() => onAddScene(ci))}>＋ New scene</button>
    </div>
  {/each}

  <button class="quiet add" onclick={() => addThenEdit(onAddChapter)}>＋ New chapter</button>
</section>

<style>
  .planner {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    padding: 0 1.5rem 3rem;
    background: var(--bg);
    font-size: 0.85rem;
    outline: none;
  }

  .bar {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin: 0 -1.5rem 0.75rem;
    padding: 0.6rem 1.5rem;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }

  .views {
    display: flex;
    border: 1px solid var(--border);
    border-radius: 5px;
    overflow: hidden;
  }

  .views button {
    padding: 0.2rem 0.7rem;
    color: var(--fg-muted);
  }

  .views button[aria-pressed="true"] {
    color: var(--fg);
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }

  .quiet {
    padding: 0.25rem 0.5rem;
    border-radius: 4px;
    color: var(--fg-muted);
  }

  .quiet:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .add {
    margin: 0.4rem 0 0 -0.5rem;
  }

  .chapter {
    margin-bottom: 1.5rem;
    border-radius: 6px;
  }

  .drop-empty {
    box-shadow: 0 0 0 2px var(--accent);
  }

  .chapter-head {
    display: flex;
    align-items: baseline;
    gap: 0.75rem;
    margin-bottom: 0.6rem;
  }

  h2,
  h3 {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    user-select: none;
  }

  h2 {
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-muted);
  }

  h3 {
    flex: 1;
    font-size: 0.9rem;
  }

  .muted,
  .words,
  .labels {
    font-size: 0.75rem;
    color: var(--fg-muted);
  }

  .words {
    font-variant-numeric: tabular-nums;
  }

  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .scene {
    position: relative;
    outline: none;
  }

  .scene.dragging {
    opacity: 0.4;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
    cursor: grab;
  }

  .status {
    flex: none;
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    border: 1.5px solid var(--fg-muted);
  }

  .status.revised {
    border-color: var(--status-revised);
    background: var(--status-revised);
  }

  .status.final {
    border-color: var(--status-final);
    background: var(--status-final);
  }

  .open {
    flex: none;
    padding: 0.05rem 0.4rem;
    border-radius: 3px;
    font-size: 0.75rem;
    color: var(--accent);
    display: none; /* leaves the title its room */
  }

  .scene:hover .open,
  .scene.active .open {
    display: block;
  }

  .open:hover {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }

  textarea {
    width: 100%;
    padding: 0.2rem 0.3rem;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--fg);
    font-family: var(--font-prose);
    font-size: 0.9rem;
    line-height: 1.45;
    resize: none;
  }

  textarea::placeholder {
    color: var(--fg-muted);
    opacity: 0.7;
  }

  textarea:focus {
    outline: none;
    border-color: var(--accent);
    background: var(--bg);
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .labels {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  select {
    padding: 0.1rem 0.2rem;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    font-size: 0.75rem;
  }

  input.rename {
    flex: 1;
    min-width: 0;
    padding: 0.05rem 0.3rem;
    border: 1px solid var(--accent);
    border-radius: 3px;
    background: var(--bg);
  }

  /* Insertion mark, in the gap beside the scene. */
  .drop-before::before,
  .drop-after::after {
    content: "";
    position: absolute;
    border-radius: 2px;
    background: var(--accent);
  }

  /* ---- Corkboard ---- */

  .corkboard ol {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
    gap: 0.9rem;
  }

  .corkboard .scene {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    height: 12rem;
    padding: 0.6rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg-panel);
  }

  .corkboard .scene.active {
    border-color: var(--accent);
  }

  .corkboard textarea {
    flex: 1;
    min-height: 0;
  }

  .corkboard .drop-before::before,
  .corkboard .drop-after::after {
    top: 0;
    bottom: 0;
    width: 3px;
  }

  .corkboard .drop-before::before {
    left: calc(-0.45rem - 2.5px);
  }

  .corkboard .drop-after::after {
    right: calc(-0.45rem - 2.5px);
  }

  /* ---- Outline ---- */

  .outline .scene {
    display: grid;
    grid-template-columns: minmax(9rem, 1fr) minmax(12rem, 3fr) minmax(10rem, 1fr);
    gap: 0.9rem;
    align-items: start;
    padding: 0.4rem 0.5rem;
    border-top: 1px solid var(--border);
  }

  .outline .scene.active {
    background: color-mix(in srgb, var(--accent) 9%, transparent);
  }

  .outline .head,
  .outline .meta {
    min-height: 1.75rem;
  }

  /* Grows with its text; older webviews keep two rows and scroll. */
  .outline textarea {
    display: block;
    field-sizing: content;
    min-height: 1.75rem;
  }

  .outline .drop-before::before,
  .outline .drop-after::after {
    left: 0;
    right: 0;
    height: 3px;
  }

  .outline .drop-before::before {
    top: -2px;
  }

  .outline .drop-after::after {
    bottom: -2px;
  }
</style>
