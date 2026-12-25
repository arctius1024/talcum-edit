<script lang="ts">
  import { tick } from "svelte";

  let {
    id,
    title,
    chapterTitle,
    position,
    pov,
    words,
    dimmed,
    onRename,
    onDone,
  }: {
    id: string;
    title: string;
    chapterTitle: string;
    /** The scene's place in its chapter, from 1; null for a sketch, which has none. */
    position: number | null;
    pov: string;
    words: number;
    /** Fades with the rest of the text in focus mode. */
    dimmed: boolean;
    /** Gets the id too: another scene may be open by the time the title is committed. */
    onRename: (id: string, title: string) => void;
    /** Renaming ended from the keyboard: the focus should go back to the text. */
    onDone: () => void;
  } = $props();

  let editing = $state(false);
  let draft = $state("");
  /** The scene being renamed. */
  let renaming = "";
  let input = $state<HTMLInputElement>();

  /** Untitled scenes are called "Scene 3" already. */
  const numbered = $derived(/^scene \d+$/i.test(title.trim()));

  async function start() {
    draft = title;
    renaming = id;
    editing = true;
    await tick();
    input?.focus();
    input?.select();
  }

  function commit() {
    if (!editing) return; // cancelled: removing the input blurs it
    editing = false;
    const name = draft.trim();
    if (name && name !== title) onRename(renaming, name);
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === "Enter") commit();
    else if (e.key === "Escape") editing = false;
    else return;
    e.preventDefault();
    onDone();
  }
</script>

<header class={{ dimmed }}>
  <p class="place">{chapterTitle}{#if position !== null && !numbered}{" · "}Scene {position}{/if}</p>
  {#if editing}
    <input aria-label="Scene title" bind:this={input} bind:value={draft} onkeydown={onKeydown} onblur={commit} />
  {:else}
    <h1><button title="Rename" onclick={start}>{title}</button></h1>
  {/if}
  <p class="facts">
    {#if pov.trim()}<span>POV {pov}</span>{/if}
    <span>{words.toLocaleString()} word{words === 1 ? "" : "s"}</span>
  </p>
</header>

<style>
  header {
    padding-bottom: 2rem;
    line-height: 1.35;
    cursor: default;
    user-select: none;
  }

  .dimmed:not(:hover, :focus-within) {
    opacity: 0.3;
  }

  p {
    margin: 0;
    font-family: var(--font-ui);
    font-size: 0.8rem;
    color: var(--fg-muted);
  }

  h1 {
    margin: 0.3rem 0;
    font-size: 1.7em;
    font-weight: 600;
  }

  h1 button,
  input {
    display: block;
    width: 100%;
    padding: 0;
    font: inherit;
    text-align: left;
    overflow-wrap: anywhere;
  }

  h1 button {
    cursor: text;
    user-select: none;
  }

  h1 button:focus-visible {
    outline: 1.5px solid var(--accent);
    outline-offset: 3px;
    border-radius: 3px;
  }

  /* The underline is a shadow, so the text below doesn't move. */
  input {
    margin: 0.3rem 0;
    font-size: 1.7em;
    font-weight: 600;
    line-height: inherit;
    background: none;
    border: none;
    outline: none;
    box-shadow: 0 1px 0 var(--accent);
  }

  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 0 1.25rem;
    font-variant-numeric: tabular-nums;
  }
</style>
