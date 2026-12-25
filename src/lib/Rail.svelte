<script lang="ts" module>
  import type { PlanView } from "./Planner.svelte";

  export type RailView = "manuscript" | PlanView | "notes" | "statistics";
</script>

<script lang="ts">
  import Menu, { type MenuItem } from "./Menu.svelte";
  import { SHORTCUTS, type ShortcutId } from "./shortcuts.ts";

  let {
    view,
    searching,
    projectMenu,
    inert,
    onView,
    onSearch,
    onShortcuts,
    onSettings,
  }: {
    view: RailView;
    /** The search panel is open; it can be, beside any view. */
    searching: boolean;
    projectMenu: MenuItem[];
    /** Ignores input, e.g. while replacing across the project. */
    inert: boolean;
    onView: (view: RailView) => void;
    onSearch: () => void;
    onShortcuts: () => void;
    onSettings: () => void;
  } = $props();

  const VIEWS: { id: RailView; label: string; shortcut?: ShortcutId; icon: string }[] = [
    {
      id: "manuscript",
      label: "Manuscript",
      icon: "M10 5.5C8.5 4.2 6 3.8 2.5 4v11.5c3.5-.2 6 .2 7.5 1.5 1.5-1.3 4-1.7 7.5-1.5V4c-3.5-.2-6 .2-7.5 1.5zM10 5.5V17",
    },
    {
      id: "corkboard",
      label: "Corkboard",
      shortcut: "corkboard",
      icon: "M3 3.5h5.5v5.5H3zM11.5 3.5H17v5.5h-5.5zM3 11.5h5.5V17H3zM11.5 11.5H17V17h-5.5z",
    },
    {
      id: "outline",
      label: "Outline",
      shortcut: "outline",
      icon: "M3 5h1M7 5h10M3 10h1M7 10h10M3 15h1M7 15h10",
    },
    {
      id: "notes",
      label: "Notes",
      shortcut: "notes",
      icon: "M4.5 2.5h7l4 4v11h-11zM11.5 2.5v4h4M7.5 10.5h5M7.5 13.5h5",
    },
    {
      id: "statistics",
      label: "Statistics",
      shortcut: "statistics",
      icon: "M3 17h14M5.5 17v-5M10 17V4M14.5 17V8.5",
    },
  ];

  /** `label`, with the shortcut's keys if it has one. */
  function hint(label: string, id?: ShortcutId) {
    const keys = SHORTCUTS.find((s) => id && s.id === id)?.keys;
    return keys ? `${label} (${keys})` : label;
  }

  let menu = $state.raw<{ top: number; left: number; opener: HTMLElement } | null>(null);

  /** Opens the project menu beside its button, or closes it. */
  function toggleMenu(opener: HTMLElement) {
    const r = opener.getBoundingClientRect();
    menu = menu ? null : { top: r.top, left: r.right + 6, opener };
  }
</script>

{#snippet icon(path: string)}
  <svg viewBox="0 0 20 20" aria-hidden="true"><path d={path} /></svg>
{/snippet}

<nav class="rail" aria-label="Views" {inert}>
  {#each VIEWS as { id, label, shortcut, icon: path } (id)}
    <button
      title={hint(label, shortcut)}
      aria-label={label}
      aria-current={view === id ? "page" : undefined}
      onclick={() => onView(id)}
    >
      {@render icon(path)}
    </button>
  {/each}
  <div class="separator"></div>
  <button title={hint("Search project", "search")} aria-label="Search project" aria-pressed={searching} onclick={onSearch}>
    {@render icon("M13.5 8.5a5 5 0 1 1-10 0 5 5 0 0 1 10 0zM12.2 12.2 17 17")}
  </button>

  <div class="space"></div>
  <button
    title="Project menu"
    aria-label="Project menu"
    aria-haspopup="menu"
    aria-expanded={menu !== null}
    onclick={(e) => toggleMenu(e.currentTarget)}
  >
    {@render icon("M2.5 5.5v10h15v-8.5H10L8 4.5H2.5z")}
  </button>
  <button title={hint("Keyboard shortcuts", "help")} aria-label="Keyboard shortcuts" onclick={onShortcuts}>
    {@render icon("M17.5 10a7.5 7.5 0 1 1-15 0 7.5 7.5 0 0 1 15 0zM7.8 8a2.2 2.2 0 1 1 3.3 1.9c-.8.5-1.1.9-1.1 1.8M10 14v.3")}
  </button>
  <button title={hint("Project settings", "settings")} aria-label="Project settings" onclick={onSettings}>
    {@render icon(
      "M3 5.5h7M14 5.5h3M14 5.5a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM3 14.5h3M10 14.5h7M10 14.5a2 2 0 1 1-4 0 2 2 0 0 1 4 0z",
    )}
  </button>
</nav>

{#if menu}
  <Menu items={projectMenu} {...menu} onClose={() => (menu = null)} />
{/if}

<style>
  .rail {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.2rem;
    min-height: 0;
    padding: 0.4rem 0;
    overflow-y: auto;
    scrollbar-width: none;
    background: var(--bg-panel);
    border-right: 1px solid var(--border);
    user-select: none;
  }

  button {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 100%;
    height: 2.3rem;
    padding: 0;
    color: var(--fg-muted);
  }

  button:hover,
  button[aria-expanded="true"] {
    color: var(--fg);
  }

  button:focus-visible {
    outline: 1.5px solid var(--accent);
    outline-offset: -3px;
    border-radius: 6px;
  }

  button[aria-current],
  button[aria-pressed="true"] {
    color: var(--accent);
  }

  /* Marks the view on screen, as in the binder. */
  button[aria-current]::before {
    content: "";
    position: absolute;
    inset: 0.35rem auto 0.35rem 0;
    width: 2px;
    background: var(--accent);
  }

  svg {
    width: 1.25rem;
    height: 1.25rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .separator {
    flex: none;
    width: 1.25rem;
    height: 1px;
    margin: 0.2rem 0;
    background: var(--border);
  }

  .space {
    flex: 1;
  }
</style>
