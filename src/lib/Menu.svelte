<script lang="ts" module>
  export interface MenuItem {
    label: string;
    keys?: string;
    disabled?: boolean;
    /** Draws a line above the item. */
    separated?: boolean;
    action: () => void;
  }
</script>

<script lang="ts">
  import { shortcutText } from "./platform.ts";
  import { onMount } from "svelte";

  let {
    items,
    top,
    left,
    opener,
    onClose,
  }: {
    items: MenuItem[];
    /** Viewport position; moved as needed to keep the menu on screen. */
    top: number;
    left: number;
    /** Gets focus back on Escape. If it is a button, clicks on it are left to it, so it can toggle the menu. */
    opener: HTMLElement | null;
    onClose: () => void;
  } = $props();

  let menu: HTMLElement;
  let size = $state({ width: 0, height: 0 });
  const MARGIN = 4;
  const x = $derived(Math.max(MARGIN, Math.min(left, window.innerWidth - size.width - MARGIN)));
  const y = $derived(Math.max(MARGIN, Math.min(top, window.innerHeight - size.height - MARGIN)));

  onMount(() => {
    const { width, height } = menu.getBoundingClientRect();
    size = { width, height };
    menu.focus({ preventScroll: true });
  });

  function choose(item: MenuItem) {
    onClose();
    item.action();
  }

  function onPointerdown(e: PointerEvent) {
    const target = e.target as Node;
    if (menu.contains(target) || (opener instanceof HTMLButtonElement && opener.contains(target))) return;
    onClose();
  }

  function onKeydown(e: KeyboardEvent) {
    const buttons = [...menu.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape") {
      opener?.focus(); // first: closing clears the props
      onClose();
    } else if (e.key === "Tab") {
      onClose();
      return;
    } else if (e.key === "ArrowDown") buttons[(at + 1) % buttons.length]?.focus();
    else if (e.key === "ArrowUp") buttons.at(at <= 0 ? -1 : at - 1)?.focus();
    else if (e.key === "Home") buttons[0]?.focus();
    else if (e.key === "End") buttons.at(-1)?.focus();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<svelte:window onpointerdown={onPointerdown} onblur={onClose} />

<div
  class="menu"
  role="menu"
  tabindex="-1"
  bind:this={menu}
  style:top="{y}px"
  style:left="{x}px"
  onkeydown={onKeydown}
  oncontextmenu={(e) => e.preventDefault()}
>
  {#each items as item, i (i)}
    {#if item.separated}<div class="separator" role="separator"></div>{/if}
    <button
      role="menuitem"
      disabled={item.disabled}
      onclick={() => choose(item)}
    >
      <span>{item.label}</span>
      {#if item.keys}<kbd>{shortcutText(item.keys)}</kbd>{/if}
    </button>
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 10;
    display: flex;
    flex-direction: column;
    min-width: 12rem;
    max-width: 22rem;
    max-height: calc(100vh - 8px);
    overflow-y: auto;
    padding: 0.25rem;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 6px;
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.15);
    outline: none;
    user-select: none;
  }

  button {
    flex: none;
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.35rem 0.5rem;
    border-radius: 4px;
    text-align: left;
    white-space: nowrap;
  }

  button span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  button:hover:not(:disabled),
  button:focus-visible {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    outline: none;
  }

  button:disabled {
    color: var(--fg-muted);
    opacity: 0.6;
    cursor: default;
  }

  .separator {
    flex: none;
    height: 1px;
    margin: 0.25rem 0.5rem;
    background: var(--border);
  }

  kbd {
    font: inherit;
    font-size: 0.75rem;
    color: var(--fg-muted);
  }
</style>
