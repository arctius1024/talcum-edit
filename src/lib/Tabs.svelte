<script module lang="ts">
  import type { SceneStatus } from "./api.ts";
  import type { Tab } from "./tabs.ts";

  export interface TabView extends Tab {
    title: string;
    /** Its chapter or folder. */
    place: string;
    /** Null for a note. */
    status: SceneStatus | null;
  }
</script>

<script lang="ts">
  import { shortcutText } from "./platform.ts";
  import Menu, { type MenuItem } from "./Menu.svelte";

  let {
    tabs,
    active,
    onSelect,
    onKeep,
    onClose,
    onMove,
  }: {
    tabs: TabView[];
    /** The key of the tab on screen. */
    active: string | null;
    onSelect: (key: string) => void;
    /** Makes a temporary tab permanent. */
    onKeep: (key: string) => void;
    onClose: (keys: string[]) => void;
    /** Moves tab `from` to sit before tab `to` (indices before the move; `to` may equal the count). */
    onMove: (from: number, to: number) => void;
  } = $props();

  let strip: HTMLElement;
  let width = $state(0);
  let menu = $state.raw<{ items: MenuItem[]; top: number; left: number; opener: HTMLElement } | null>(null);
  let dragging = $state<number | null>(null);
  let dropAt = $state<number | null>(null);

  // Keep the tab on screen in sight, however it was opened.
  $effect(() => {
    void [tabs.length, width];
    if (active) strip.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  function openMenu(tab: TabView, opener: HTMLElement, at?: { top: number; left: number }) {
    const r = opener.getBoundingClientRect();
    const others = tabs.filter((t) => t.key !== tab.key).map((t) => t.key);
    menu = {
      items: [
        ...(tab.temporary ? [{ label: "Keep open", action: () => onKeep(tab.key) }] : []),
        { label: "Close", keys: "Ctrl+W", action: () => onClose([tab.key]) },
        { label: "Close others", disabled: !others.length, action: () => onClose(others) },
        { label: "Close all", action: () => onClose([...others, tab.key]) },
      ],
      top: at?.top ?? r.bottom,
      left: at?.left ?? r.left,
      opener,
    };
  }

  function onKeydown(e: KeyboardEvent, tab: TabView) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const el = e.currentTarget as HTMLElement;
    const all = [...strip.querySelectorAll<HTMLElement>('[role="tab"]')];
    const at = all.indexOf(el);
    if (e.key === "ArrowRight") all[(at + 1) % all.length].focus();
    else if (e.key === "ArrowLeft") all.at(at - 1)?.focus();
    else if (e.key === "Home") all[0].focus();
    else if (e.key === "End") all.at(-1)?.focus();
    else if (e.key === "Enter" || e.key === " ") onSelect(tab.key);
    else if (e.key === "Delete") onClose([tab.key]);
    else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) openMenu(tab, el);
    else return;
    e.preventDefault();
  }

  function onDragstart(e: DragEvent, i: number) {
    dragging = i;
    if (e.dataTransfer) {
      e.dataTransfer.setData("text/plain", ""); // WebKit won't start a drag without data
      e.dataTransfer.effectAllowed = "move";
    }
  }

  function onDragover(e: DragEvent) {
    if (dragging === null) return; // something else, e.g. a scene from the binder
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    const all = [...strip.querySelectorAll('[role="tab"]')];
    const at = all.findIndex((el) => {
      const r = el.getBoundingClientRect();
      return e.clientX < r.left + r.width / 2;
    });
    const to = at < 0 ? all.length : at;
    dropAt = to === dragging || to === dragging + 1 ? null : to;
  }

  function onDrop(e: DragEvent) {
    if (dragging === null) return;
    e.preventDefault();
    if (dropAt !== null) onMove(dragging, dropAt);
    endDrag();
  }

  function endDrag() {
    dragging = dropAt = null;
  }
</script>

<div
  class="strip"
  role="tablist"
  aria-label="Open scenes and notes"
  tabindex="-1"
  bind:this={strip}
  bind:clientWidth={width}
  onwheel={(e) => {
    if (!e.deltaX) strip.scrollLeft += e.deltaY;
  }}
  ondragover={onDragover}
  ondragleave={(e) => !strip.contains(e.relatedTarget as Node | null) && (dropAt = null)}
  ondrop={onDrop}
>
  {#each tabs as tab, i (tab.key)}
    <div
      class={[
        "tab",
        {
          temporary: tab.temporary,
          dragging: dragging === i,
          "drop-before": dropAt === i,
          "drop-after": i === tabs.length - 1 && dropAt === tabs.length,
        },
      ]}
      role="tab"
      aria-selected={tab.key === active}
      tabindex={tab.key === active || (i === 0 && !tabs.some((t) => t.key === active)) ? 0 : -1}
      title={`${tab.place ? `${tab.place} › ` : ""}${tab.title}${tab.temporary ? "\nTemporary: type in it or double-click here to keep it open" : ""}`}
      draggable="true"
      onclick={() => onSelect(tab.key)}
      ondblclick={() => onKeep(tab.key)}
      onmousedown={(e) => e.button === 1 && e.preventDefault()}
      onauxclick={(e) => e.button === 1 && onClose([tab.key])}
      oncontextmenu={(e) => {
        e.preventDefault();
        openMenu(tab, e.currentTarget, { top: e.clientY, left: e.clientX });
      }}
      onkeydown={(e) => onKeydown(e, tab)}
      ondragstart={(e) => onDragstart(e, i)}
      ondragend={endDrag}
    >
      {#if tab.status}
        <span class={["dot", tab.status]}></span>
      {:else}
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 2.5h5L12.5 6v7.5H4zM9 2.5V6h3.5M6 8.5h4.5M6 11h3" /></svg>
      {/if}
      <span class="title">{tab.title}</span>
      <button
        class="close"
        title={shortcutText("Close (Ctrl+W)")}
        aria-label={`Close ${tab.title}`}
        tabindex="-1"
        onclick={(e) => {
          e.stopPropagation();
          onClose([tab.key]);
        }}
        ondblclick={(e) => e.stopPropagation()}
      >
        ✕
      </button>
    </div>
  {/each}
</div>

{#if menu}
  <Menu {...menu} onClose={() => (menu = null)} />
{/if}

<style>
  .strip {
    display: flex;
    height: 100%;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    background: var(--bg-panel);
    box-shadow: inset 0 -1px var(--border);
    outline: none;
    user-select: none;
  }

  .strip::-webkit-scrollbar {
    display: none;
  }

  .tab {
    position: relative;
    flex: none;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    max-width: 15rem;
    padding: 0 0.4rem 0 0.8rem;
    border-right: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
    color: var(--fg-muted);
    cursor: pointer;
  }

  .tab:hover {
    color: var(--fg);
  }

  .tab[aria-selected="true"] {
    color: var(--fg);
    background: var(--bg);
    border-bottom-color: transparent;
    box-shadow: inset 0 2px var(--accent);
  }

  .tab:focus-visible {
    outline: 1px solid var(--accent);
    outline-offset: -2px;
  }

  .tab.dragging {
    opacity: 0.4;
  }

  .drop-before::before,
  .drop-after::before {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    width: 2px;
    background: var(--accent);
  }

  .drop-after::before {
    left: auto;
    right: 0;
  }

  .title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .temporary .title {
    font-style: italic;
  }

  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    border: 1px solid var(--fg-muted);
    border-radius: 50%;
  }

  .dot.revised {
    border-color: var(--status-revised);
    background: var(--status-revised);
  }

  .dot.final {
    border-color: var(--status-final);
    background: var(--status-final);
  }

  svg {
    flex: none;
    width: 13px;
    height: 13px;
    fill: none;
    stroke: currentColor;
    stroke-linejoin: round;
  }

  .close {
    flex: none;
    padding: 0.15rem 0.3rem;
    border-radius: 3px;
    font-size: 0.65rem;
    color: var(--fg-muted);
    visibility: hidden;
  }

  .tab:hover .close,
  .tab[aria-selected="true"] .close {
    visibility: visible;
  }

  .close:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 10%, transparent);
  }
</style>
