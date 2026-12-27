<script lang="ts">
  import { IS_MAC, modKey } from "./platform.ts";
  import { tick } from "svelte";
  import type { Manifest, Scene } from "./api.ts";
  import {
    BOOK,
    SKETCHES,
    SKETCHES_AT,
    chapterStatus,
    groupAt,
    renumbered,
    shortCount,
    wordsByStatus,
  } from "./binder.ts";
  import Menu, { type MenuItem } from "./Menu.svelte";

  let {
    manifest,
    activeId,
    counts,
    folded,
    onFold,
    onSelect,
    onAddScene,
    onAddChapter,
    onAddSketch,
    onRenameProject,
    onRenameChapter,
    onRenumberChapters,
    onRenameScene,
    onMoveChapter,
    onMoveScene,
    onDropChapter,
    onDropScene,
    onDeleteChapter,
    onDeleteScene,
  }: {
    manifest: Manifest;
    activeId: string | null;
    counts: Record<string, number>;
    /** Ids of the folded chapters, and `BOOK` and `SKETCHES` if those are. */
    folded: string[];
    onFold: (folded: string[]) => void;
    /** Opens a scene, in a tab of its own if `keep`. */
    onSelect: (sceneId: string, keep?: boolean) => void;
    onAddScene: (ci: number) => void;
    onAddChapter: () => void;
    onAddSketch: () => void;
    onRenameProject: (title: string) => void;
    onRenameChapter: (ci: number, title: string) => void;
    /** Makes the numbers in "Chapter N" titles follow the chapters' order. */
    onRenumberChapters: () => void;
    /** In this and the callbacks below, `ci` can be `SKETCHES_AT`. */
    onRenameScene: (ci: number, si: number, title: string) => void;
    onMoveChapter: (ci: number, delta: number) => Promise<void>;
    onMoveScene: (ci: number, si: number, delta: number) => Promise<void>;
    /** Moves chapter `from` to sit before chapter `to` (indices before the move; `to` may equal the count). */
    onDropChapter: (from: number, to: number) => void;
    /** Moves a scene to sit before scene `toSi` of chapter `toCi` (indices before the move; `toSi` may equal the count). */
    onDropScene: (fromCi: number, fromSi: number, toCi: number, toSi: number) => void;
    onDeleteChapter: (ci: number) => void;
    onDeleteScene: (ci: number, si: number) => void;
  } = $props();

  let tree: HTMLElement;

  // ---- Tree -----------------------------------------------------------------

  type Item = { id: string; title: string } & (
    | { kind: "book" }
    | { kind: "chapter"; ci: number }
    | { kind: "sketches" }
    | { kind: "scene"; ci: number; si: number }
  );

  /** A folded chapter a dragged scene is held over: open until the drag ends. */
  let sprung = $state<string | null>(null);
  const isOpen = (id: string) => !folded.includes(id) || id === sprung;

  /** The rows on screen, top to bottom. */
  const items = $derived.by(() => {
    const rows: Item[] = [{ kind: "book", id: BOOK, title: manifest.title }];
    const addScenes = (scenes: Scene[], ci: number) =>
      scenes.forEach((s, si) => rows.push({ kind: "scene", id: s.id, title: s.title, ci, si }));
    if (isOpen(BOOK)) {
      for (const [ci, { id, title, scenes }] of manifest.chapters.entries()) {
        rows.push({ kind: "chapter", id, title, ci });
        if (isOpen(id)) addScenes(scenes, ci);
      }
    }
    rows.push({ kind: "sketches", id: SKETCHES, title: "Sketches" });
    if (isOpen(SKETCHES)) addScenes(manifest.sketches, SKETCHES_AT);
    return rows;
  });

  const activeChapter = $derived(manifest.chapters.findIndex((c) => c.scenes.some((s) => s.id === activeId)));
  const sketchActive = $derived(manifest.sketches.some((s) => s.id === activeId));
  const allFolded = $derived(manifest.chapters.every((c) => folded.includes(c.id)));

  /** The row last focused; Tab enters the tree there, or at the open scene. */
  let focusedId = $state<string | null>(null);
  const tabId = $derived(
    [focusedId, activeId, manifest.chapters[activeChapter]?.id].find((id) => items.some((i) => i.id === id)) ?? BOOK,
  );

  function setOpen(id: string, open: boolean) {
    if (open !== folded.includes(id)) return;
    onFold(open ? folded.filter((f) => f !== id) : [...folded, id]);
  }

  /** Folds or opens every chapter, keeping the book itself open and the sketches as they are. */
  function foldAll(fold: boolean) {
    const sketches = folded.filter((id) => id === SKETCHES);
    onFold(fold ? [...sketches, ...manifest.chapters.map((c) => c.id)] : sketches);
  }

  const row = (id: string) => tree.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`);

  async function focusRow(id: string) {
    await tick();
    row(id)?.focus();
  }

  const itemAt = (target: EventTarget | null) => {
    const id = (target as Element).closest<HTMLElement>("[data-id]")?.dataset.id;
    return items.find((i) => i.id === id);
  };

  // Keep the open scene in sight, however it was opened.
  $effect(() => {
    if (activeId) row(activeId)?.firstElementChild?.scrollIntoView({ block: "nearest" });
  });

  function activate(item: Item) {
    if (item.kind === "scene") onSelect(item.id);
    else setOpen(item.id, !isOpen(item.id));
  }

  function onTreeClick(e: MouseEvent) {
    if ((e.target as Element).closest("input, button")) return;
    const item = itemAt(e.target);
    if (item?.kind === "scene") onSelect(item.id, modKey(e));
    else if (item) activate(item);
  }

  function onTreeAuxclick(e: MouseEvent) {
    const item = e.button === 1 ? itemAt(e.target) : undefined;
    if (item?.kind === "scene") onSelect(item.id, true);
  }

  function onTreeDblclick(e: MouseEvent) {
    const item = (e.target as Element).closest(".title") && itemAt(e.target);
    if (item) startRename(item);
  }

  async function move(item: Item, delta: number) {
    if (item.kind === "book" || item.kind === "sketches") return;
    if (item.kind === "chapter") await onMoveChapter(item.ci, delta);
    else await onMoveScene(item.ci, item.si, delta);
    await focusRow(item.id);
  }

  function remove(item: Item) {
    if (item.kind === "chapter") onDeleteChapter(item.ci);
    else if (item.kind === "scene") onDeleteScene(item.ci, item.si);
  }

  function onTreeKeydown(e: KeyboardEvent) {
    // Only for the rows themselves, not a rename field or button in one.
    if (!(e.target as Element).matches("[data-id]") || e.ctrlKey || e.metaKey) return;
    const item = itemAt(e.target);
    if (!item) return;
    const at = items.indexOf(item);
    const folds = item.kind !== "scene";
    if (e.altKey) {
      if (e.key === "ArrowUp") move(item, -1);
      else if (e.key === "ArrowDown") move(item, 1);
      else return;
    } else if (e.key === "ArrowDown") focusRow(items[Math.min(at + 1, items.length - 1)].id);
    else if (e.key === "ArrowUp") focusRow(items[Math.max(at - 1, 0)].id);
    else if (e.key === "Home") focusRow(items[0].id);
    else if (e.key === "End") focusRow(items[items.length - 1].id);
    else if (e.key === "ArrowRight") {
      if (folds && !isOpen(item.id)) setOpen(item.id, true);
      else if (folds && items[at + 1]?.kind === (item.kind === "book" ? "chapter" : "scene")) focusRow(items[at + 1].id);
    } else if (e.key === "ArrowLeft") {
      if (folds && isOpen(item.id)) setOpen(item.id, false);
      else if (item.kind === "chapter") focusRow(BOOK);
      else if (item.kind === "scene") focusRow(groupAt(manifest, item.ci).id);
    } else if (e.key === "Enter" || e.key === " ") activate(item);
    else if (e.key === "F2") startRename(item);
    else if (e.key === "Delete" || (IS_MAC && e.key === "Backspace")) remove(item);
    else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) openRowMenu(item);
    else return;
    e.preventDefault();
  }

  // ---- Menus ----------------------------------------------------------------

  let menu = $state.raw<{ items: MenuItem[]; top: number; left: number; opener: HTMLElement | null } | null>(null);

  /** Opens a menu below `button`, or closes it if it is the one showing. */
  function toggleMenu(button: HTMLElement, menuItems: MenuItem[]) {
    if (menu?.opener === button) {
      menu = null;
      return;
    }
    const r = button.getBoundingClientRect();
    menu = { items: menuItems, top: r.bottom + 4, left: r.left, opener: button };
  }

  function openRowMenu(item: Item, at?: { top: number; left: number }) {
    const opener = row(item.id);
    const r = opener?.firstElementChild?.getBoundingClientRect();
    menu = { items: rowMenu(item), top: at?.top ?? r?.bottom ?? 0, left: at?.left ?? (r?.left ?? 0) + 24, opener };
  }

  function onContextmenu(e: MouseEvent) {
    if ((e.target as Element).closest("input")) return; // keep cut, copy and paste
    e.preventDefault();
    const item = itemAt(e.target);
    if (item) openRowMenu(item, { top: e.clientY, left: e.clientX });
  }

  function rowMenu(item: Item): MenuItem[] {
    const rename = { label: "Rename", keys: "F2", action: () => startRename(item) };
    const openInTab = { label: "Open in new tab", keys: "Ctrl+click", action: () => onSelect(item.id, true) };
    const { chapters } = manifest;
    if (item.kind === "book") {
      const titles = chapters.map((c) => c.title);
      const inOrder = renumbered(titles).every((title, ci) => title === titles[ci]);
      return [
        rename,
        { label: "New chapter", action: onAddChapter },
        { label: "Renumber chapters", separated: true, disabled: inOrder, action: onRenumberChapters },
      ];
    }
    if (item.kind === "sketches") return [{ label: "New sketch", keys: "Ctrl+Alt+K", action: onAddSketch }];
    if (item.kind === "scene" && item.ci === SKETCHES_AT) {
      return [
        openInTab,
        rename,
        {
          label: "Move to chapter…",
          separated: true,
          disabled: !chapters.length,
          action: () => openChapterMenu(item),
        },
        { label: "Move up", keys: "Alt+↑", disabled: item.si === 0, action: () => move(item, -1) },
        {
          label: "Move down",
          keys: "Alt+↓",
          disabled: item.si === manifest.sketches.length - 1,
          action: () => move(item, 1),
        },
        { label: "Move to trash…", keys: "Del", separated: true, action: () => remove(item) },
      ];
    }
    const lastChapter = item.ci === chapters.length - 1;
    const first = item.ci === 0 && (item.kind === "chapter" || item.si === 0);
    const last = lastChapter && (item.kind === "chapter" || item.si === chapters[item.ci].scenes.length - 1);
    return [
      ...(item.kind === "scene" ? [openInTab] : []),
      rename,
      ...(item.kind === "chapter" ? [{ label: "New scene", action: () => onAddScene(item.ci) }] : []),
      { label: "Move up", keys: "Alt+↑", separated: true, disabled: first, action: () => move(item, -1) },
      { label: "Move down", keys: "Alt+↓", disabled: last, action: () => move(item, 1) },
      ...(item.kind === "scene"
        ? [
            {
              label: "Move to sketches",
              action: () => onDropScene(item.ci, item.si, SKETCHES_AT, manifest.sketches.length),
            },
          ]
        : []),
      { label: "Move to trash…", keys: "Del", separated: true, action: () => remove(item) },
    ];
  }

  /** The chapters a sketch can be moved to the end of. */
  function openChapterMenu(item: Item & { kind: "scene" }) {
    const opener = row(item.id);
    const r = opener?.firstElementChild?.getBoundingClientRect();
    menu = {
      items: manifest.chapters.map(({ title, scenes }, ci) => ({
        label: title,
        action: () => onDropScene(item.ci, item.si, ci, scenes.length),
      })),
      top: r?.bottom ?? 0,
      left: (r?.left ?? 0) + 24,
      opener,
    };
  }

  /** New scenes go to the open scene's chapter, else the last one. */
  function addMenu(): MenuItem[] {
    const ci = activeChapter >= 0 ? activeChapter : manifest.chapters.length - 1;
    const chapter = manifest.chapters[ci];
    return [
      {
        label: chapter ? `New scene in “${chapter.title}”` : "New scene",
        disabled: !chapter,
        action: () => onAddScene(ci),
      },
      { label: "New chapter", action: onAddChapter },
      { label: "New sketch", keys: "Ctrl+Alt+K", action: onAddSketch },
    ];
  }

  // ---- Renaming ---------------------------------------------------------------

  let editingId = $state<string | null>(null);
  let draft = $state("");

  async function startRename(item: Item) {
    if (item.kind === "sketches") return;
    editingId = item.id;
    draft = item.title;
    await tick();
    tree.querySelector<HTMLInputElement>("input.rename")?.select();
  }

  function commitRename(item: Item) {
    if (editingId !== item.id) return; // the field also blurs as it is removed
    const title = draft.trim();
    editingId = null;
    if (!title || title === item.title) return;
    if (item.kind === "book") onRenameProject(title);
    else if (item.kind === "chapter") onRenameChapter(item.ci, title);
    else if (item.kind === "scene") onRenameScene(item.ci, item.si, title);
  }

  function renameKeys(e: KeyboardEvent, item: Item) {
    if (e.key === "Enter") commitRename(item);
    else if (e.key === "Escape") editingId = null;
    else return;
    e.preventDefault();
    focusRow(item.id);
  }

  // ---- Drag and drop --------------------------------------------------------

  type Drag = { kind: "scene"; ci: number; si: number } | { kind: "chapter"; ci: number };
  /** An insertion point: before scene `si` of chapter `ci`, or before chapter `ci`. */
  type Drop = Drag;

  let drag = $state<Drag | null>(null);
  let drop = $state<Drop | null>(null);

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
    unspring();
  }

  const SPRING_MS = 600;
  let springTimer: ReturnType<typeof setTimeout> | undefined;
  let springing: string | null = null;

  /** Opens a folded chapter once a scene has been held over it for a moment. */
  function spring(id: string) {
    if (springing === id || isOpen(id)) return;
    clearTimeout(springTimer);
    springing = id;
    springTimer = setTimeout(() => (sprung = id), SPRING_MS);
  }

  function unspring() {
    clearTimeout(springTimer);
    springing = sprung = null;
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

  /**
   * Chapter drags drop before/after the chapter; scene drags onto its header drop first in it.
   * Also for the sketches, where chapters can't go.
   */
  function chapterDragover(e: DragEvent, ci: number) {
    if (drag?.kind === "chapter" && ci === SKETCHES_AT) drop = null;
    else if (drag?.kind === "chapter") offer(e, { kind: "chapter", ci: lowerHalf(e) ? ci + 1 : ci });
    else if ((e.target as Element).closest(".chapter-row")) {
      offer(e, { kind: "scene", ci, si: 0 });
      if (drag) spring(groupAt(manifest, ci).id);
    } else if (springing !== sprung) {
      clearTimeout(springTimer); // moved on before it opened
      springing = sprung;
    }
  }

  function onDrop(e: DragEvent) {
    e.preventDefault();
    const d = drag;
    const t = drop;
    endDrag();
    if (d?.kind === "scene" && t?.kind === "scene") {
      setOpen(groupAt(manifest, t.ci).id, true); // show where it went
      onDropScene(d.ci, d.si, t.ci, t.si);
    }
    if (d?.kind === "chapter" && t?.kind === "chapter") onDropChapter(d.ci, t.ci);
  }

  function onDragleave(e: DragEvent) {
    if (tree.contains(e.relatedTarget as Node | null)) return;
    drop = null;
    clearTimeout(springTimer);
    springing = sprung;
  }

  const sceneDropAt = (ci: number, si: number) => drop?.kind === "scene" && drop.ci === ci && drop.si === si;
  const chapterDropAt = (ci: number) => drop?.kind === "chapter" && drop.ci === ci;

  const chapterWords = (ci: number) =>
    manifest.chapters[ci].scenes.reduce((sum, s) => sum + (counts[s.file] ?? 0), 0);

  const bookWords = $derived(manifest.chapters.reduce((sum, _, ci) => sum + chapterWords(ci), 0));
  const goalReached = $derived(manifest.wordGoal ? bookWords / manifest.wordGoal : 0);

  /** The progress bar's parts, most finished first; past the goal, they share the whole bar. */
  const progress = $derived.by(() => {
    const words = wordsByStatus(manifest.chapters, counts);
    const whole = Math.max(manifest.wordGoal ?? 0, bookWords, 1);
    return (["final", "revised", "draft"] as const).map((status) => ({
      status,
      words: words[status],
      width: (words[status] / whole) * 100,
    }));
  });
  const progressText = $derived(progress.map((p) => `${p.words.toLocaleString()} ${p.status}`).join(" · "));
</script>

{#snippet content(item: Item, count: number, noun = "word")}
  {#if editingId === item.id}
    <!-- svelte-ignore a11y_autofocus -->
    <input
      class="rename"
      aria-label="New title"
      bind:value={draft}
      autofocus
      onkeydown={(e) => renameKeys(e, item)}
      onblur={() => commitRename(item)}
    />
  {:else}
    <span class="title" title={item.title}>{item.title}</span>
    <span class="count" title="{count.toLocaleString()} {noun}{count === 1 ? '' : noun === 'sketch' ? 'es' : 's'}">{count ? shortCount(count) : ""}</span>
    <button
      class="more"
      title="Actions"
      aria-haspopup="menu"
      tabindex="-1"
      onclick={(e) => toggleMenu(e.currentTarget, rowMenu(item))}
    >
      ⋯
    </button>
  {/if}
{/snippet}

{#snippet arrow(id: string)}
  <svg class={["arrow", { open: isOpen(id) }]} viewBox="0 0 10 10" aria-hidden="true"><path d="M3 1.5 7 5 3 8.5z" /></svg>
{/snippet}

{#snippet sceneRow(scene: Scene, ci: number, si: number, last: boolean)}
  <li
    role="treeitem"
    aria-selected={scene.id === activeId}
    aria-label="{scene.title}, {scene.status}"
    data-id={scene.id}
    tabindex={tabId === scene.id ? 0 : -1}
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
          blank: !counts[scene.file],
          "drop-before": sceneDropAt(ci, si),
          "drop-after": last && sceneDropAt(ci, si + 1),
        },
      ]}
    >
      <span class={["marker status", scene.status]} title={scene.status}></span>
      {@render content(
        { kind: "scene", id: scene.id, title: scene.title, ci, si },
        counts[scene.file] ?? 0,
      )}
    </div>
  </li>
{/snippet}

<nav class="binder" aria-label="Manuscript">
  <header>
    <h2>Manuscript</h2>
    <button
      class="tool"
      title="Add a scene or chapter"
      aria-haspopup="menu"
      onclick={(e) => toggleMenu(e.currentTarget, addMenu())}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3 8h10" /></svg>
    </button>
    <button
      class="tool"
      title={allFolded ? "Expand all chapters" : "Collapse all chapters"}
      disabled={!manifest.chapters.length}
      onclick={() => foldAll(!allFolded)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d={allFolded ? "M4.5 6 8 2.5 11.5 6M4.5 10 8 13.5 11.5 10" : "M4.5 2.5 8 6l3.5-3.5M4.5 13.5 8 10l3.5 3.5"} />
      </svg>
    </button>
  </header>

  <ul
    class="tree"
    role="tree"
    tabindex="-1"
    aria-label="Manuscript"
    bind:this={tree}
    onclick={onTreeClick}
    onmousedown={(e) => e.button === 1 && e.preventDefault()}
    onauxclick={onTreeAuxclick}
    ondblclick={onTreeDblclick}
    onkeydown={onTreeKeydown}
    oncontextmenu={onContextmenu}
    onfocusin={(e) => (focusedId = itemAt(e.target)?.id ?? focusedId)}
    ondrop={onDrop}
    ondragleave={onDragleave}
  >
    <li
      role="treeitem"
      aria-selected="false"
      aria-expanded={isOpen(BOOK)}
      aria-label={manifest.title}
      data-id={BOOK}
      tabindex={tabId === BOOK ? 0 : -1}
    >
      <div class={["row book-row", { holds: activeChapter >= 0 && !isOpen(BOOK) }]}>
        {@render arrow(BOOK)}
        <span class="marker book"></span>
        {@render content({ kind: "book", id: BOOK, title: manifest.title }, bookWords)}
      </div>

      {#if isOpen(BOOK)}
        <ul role="group">
          {#each manifest.chapters as chapter, ci (chapter.id)}
            {const status = $derived(chapterStatus(chapter))}
            <li
              role="treeitem"
              aria-selected="false"
              aria-expanded={isOpen(chapter.id)}
              aria-label={status ? `${chapter.title}, ${status}` : chapter.title}
              data-id={chapter.id}
              tabindex={tabId === chapter.id ? 0 : -1}
              class={{
                dragging: drag?.kind === "chapter" && drag.ci === ci,
                "drop-before": chapterDropAt(ci),
                "drop-after": ci === manifest.chapters.length - 1 && chapterDropAt(ci + 1),
              }}
              draggable={editingId === null}
              ondragstart={(e) => startDrag(e, { kind: "chapter", ci })}
              ondragend={endDrag}
              ondragover={(e) => chapterDragover(e, ci)}
            >
              <div
                class={[
                  "row chapter-row",
                  {
                    holds: ci === activeChapter && !isOpen(chapter.id),
                    "drop-after": (!isOpen(chapter.id) || chapter.scenes.length === 0) && sceneDropAt(ci, 0),
                  },
                ]}
              >
                {@render arrow(chapter.id)}
                <span class={["marker chapter", status]} title={status}></span>
                {@render content({ kind: "chapter", id: chapter.id, title: chapter.title, ci }, chapterWords(ci))}
              </div>

              {#if isOpen(chapter.id)}
                <ul role="group">
                  {#each chapter.scenes as scene, si (scene.id)}
                    {@render sceneRow(scene, ci, si, si === chapter.scenes.length - 1)}
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </li>

    <li
      class="sketches"
      role="treeitem"
      aria-selected="false"
      aria-expanded={isOpen(SKETCHES)}
      aria-label="Sketches, {manifest.sketches.length}"
      data-id={SKETCHES}
      tabindex={tabId === SKETCHES ? 0 : -1}
      ondragover={(e) => chapterDragover(e, SKETCHES_AT)}
    >
      <div
        class={[
          "row chapter-row",
          {
            holds: sketchActive && !isOpen(SKETCHES),
            "drop-after": (!isOpen(SKETCHES) || !manifest.sketches.length) && sceneDropAt(SKETCHES_AT, 0),
          },
        ]}
        title="Scenes without a place in the book yet. They aren't counted or exported."
      >
        {@render arrow(SKETCHES)}
        <span class="marker sketchbook"></span>
        {@render content({ kind: "sketches", id: SKETCHES, title: "Sketches" }, manifest.sketches.length, "sketch")}
      </div>

      {#if isOpen(SKETCHES)}
        <ul role="group">
          {#each manifest.sketches as scene, si (scene.id)}
            {@render sceneRow(scene, SKETCHES_AT, si, si === manifest.sketches.length - 1)}
          {/each}
        </ul>
      {/if}
    </li>
  </ul>

  {#if manifest.wordGoal}
    <section class="progress" title="Words: {progressText}">
      <h3>Draft progress</h3>
      <div
        class="track"
        role="progressbar"
        aria-label="Draft progress"
        aria-valuenow={Math.min(Math.floor(goalReached * 100), 100)}
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuetext="{Math.floor(goalReached * 100)}%: {progressText}"
      >
        {#each progress as { status, width } (status)}
          <div class={status} style:width="{width}%"></div>
        {/each}
      </div>
      <p>
        <span>{bookWords.toLocaleString()} / {manifest.wordGoal.toLocaleString()}</span>
        <span>{Math.floor(goalReached * 100)}%</span>
      </p>
    </section>
  {/if}
</nav>

{#if menu}
  {#key menu}
    <Menu {...menu} onClose={() => (menu = null)} />
  {/key}
{/if}

<style>
  .binder {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--bg-panel);
    border-right: 1px solid var(--border);
    user-select: none;
  }

  header {
    display: flex;
    align-items: center;
    gap: 0.15rem;
    padding: 0.5rem 0.4rem 0.5rem 0.8rem;
    border-bottom: 1px solid var(--border);
  }

  h2,
  h3 {
    margin: 0;
    font-size: 0.7rem;
    font-weight: 500;
    text-transform: uppercase;
    letter-spacing: 0.12em;
    color: var(--fg-muted);
  }

  h2 {
    flex: 1;
  }

  .tool {
    display: grid;
    place-items: center;
    width: 1.7rem;
    height: 1.7rem;
    padding: 0;
    border-radius: 4px;
    color: var(--fg-muted);
  }

  .tool:hover:not(:disabled) {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 8%, transparent);
  }

  .tool:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .tool svg {
    width: 1rem;
    height: 1rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.3;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .tree {
    flex: 0 1 auto;
    min-height: 0;
    overflow-y: auto;
    padding: 0.4rem 0;
    outline: none;
  }

  li {
    outline: none;
  }

  li:focus-visible > .row {
    outline: 1.5px solid var(--accent);
    outline-offset: -1.5px;
  }

  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.45rem;
    height: 1.85rem;
    padding-right: 0.6rem;
    cursor: pointer;
  }

  .book-row {
    padding-left: 0.6rem;
    font-weight: 600;
  }

  .chapter-row {
    padding-left: 1.5rem;
  }

  /* Its dot lines up with the chapter titles. */
  .scene-row {
    padding-left: 3.6rem;
  }

  /* Beside the book, not in it. */
  .sketches {
    margin-top: 0.4rem;
    padding-top: 0.4rem;
    border-top: 1px solid var(--border);
  }

  .sketches .chapter-row {
    padding-left: 0.6rem;
    font-weight: 600;
  }

  .sketches .scene-row {
    padding-left: 2.7rem;
  }

  .row:hover {
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .scene-row.active {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }

  /* Marks the open scene, or the folded row it is in. */
  .scene-row.active::before,
  .holds::before {
    content: "";
    position: absolute;
    inset: 0 auto 0 0;
    width: 2px;
    background: var(--accent);
  }

  .arrow {
    flex: none;
    width: 0.6rem;
    height: 0.6rem;
    fill: var(--fg-muted);
    transition: transform 0.1s;
  }

  .arrow.open {
    transform: rotate(90deg);
  }

  .marker {
    flex: none;
    width: 0.5rem;
    height: 0.5rem;
  }

  .marker.book {
    border-radius: 1.5px;
    background: var(--accent);
  }

  .marker.sketchbook {
    border: 1.5px dashed var(--fg-muted);
    border-radius: 1.5px;
  }

  .marker.chapter {
    border-radius: 1.5px;
    background: color-mix(in srgb, var(--fg-muted) 65%, transparent);
  }

  .marker.status {
    border-radius: 50%;
    border: 1.5px solid var(--fg-muted);
  }

  .marker.revised {
    border-color: var(--status-revised);
    background: var(--status-revised);
  }

  .marker.final {
    border-color: var(--status-final);
    background: var(--status-final);
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Scenes with no text yet. */
  .blank .title {
    font-style: italic;
    color: var(--fg-muted);
  }

  .count {
    font-size: 0.75rem;
    font-weight: 400;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }

  .more {
    display: none;
    padding: 0 0.3rem;
    border-radius: 3px;
    line-height: 1.3;
    color: var(--fg-muted);
  }

  .more:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 10%, transparent);
  }

  .row:hover .more {
    display: block;
  }

  .row:hover .count {
    display: none;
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

  input.rename {
    flex: 1;
    min-width: 0;
    background: var(--bg);
    border: 1px solid var(--accent);
    border-radius: 3px;
    padding: 0.1rem 0.3rem;
  }

  .progress {
    flex: none;
    padding: 0.7rem 0.8rem;
  }

  .track {
    display: flex;
    height: 4px;
    margin: 0.45rem 0 0.35rem;
    border-radius: 2px;
    background: var(--border);
    overflow: hidden;
  }

  .track .draft {
    background: color-mix(in srgb, var(--fg-muted) 65%, transparent);
  }

  .track .revised {
    background: var(--status-revised);
  }

  .track .final {
    background: var(--status-final);
  }

  .progress p {
    display: flex;
    justify-content: space-between;
    margin: 0;
    font-size: 0.75rem;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }
</style>
