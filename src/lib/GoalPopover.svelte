<script lang="ts">
  import { onMount } from "svelte";

  let {
    wordGoal,
    onSave,
    onClose,
  }: {
    wordGoal: number | null;
    /** Called with the new goal, or `null` to clear it. */
    onSave: (wordGoal: number | null) => void;
    onClose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let draft = $state(wordGoal === null ? "" : String(wordGoal));
  let panel: HTMLFormElement;

  /** Parses the draft as a positive whole number; blank or zero clears the goal. */
  function parsed(): number | null | undefined {
    const text = draft.trim().replace(/[,_\s]/g, "");
    if (text === "" || text === "0") return null;
    if (!/^\d+$/.test(text)) return undefined;
    const n = Number(text);
    return n <= 4_294_967_295 ? n : undefined; // Rust side is u32
  }

  const valid = $derived(parsed() !== undefined);

  function submit(e: SubmitEvent) {
    e.preventDefault();
    const goal = parsed();
    if (goal === undefined) return;
    onSave(goal);
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  }

  // Clicks inside the parent element (which holds the toggle button) are left
  // to the parent, so the toggle doesn't close and immediately reopen us.
  function onPointerdown(e: PointerEvent) {
    if (!panel.parentElement?.contains(e.target as Node)) onClose();
  }

  onMount(() => {
    const input = panel.querySelector("input");
    input?.focus();
    input?.select();
  });
</script>

<svelte:window onpointerdown={onPointerdown} onkeydown={onKeydown} />

<form class="goals" bind:this={panel} onsubmit={submit}>
  <label>
    Project word goal
    <input bind:value={draft} inputmode="numeric" placeholder="e.g. 80000" aria-invalid={!valid} />
  </label>
  <div class="buttons">
    <button type="button" onclick={() => onSave(null)} disabled={wordGoal === null}>Clear</button>
    <button type="submit" class="primary" disabled={!valid}>Save</button>
  </div>
</form>

<style>
  .goals {
    position: absolute;
    right: 0;
    bottom: calc(100% + 0.5rem);
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    width: 15rem;
    padding: 0.75rem;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: 6px;
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.15);
    font-size: 0.8rem;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  input {
    padding: 0.3rem 0.4rem;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 4px;
    font-variant-numeric: tabular-nums;
  }

  input:focus {
    outline: none;
    border-color: var(--accent);
  }

  input[aria-invalid="true"] {
    border-color: #c0392b;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 0.4rem;
  }

  .buttons button {
    padding: 0.25rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 4px;
  }

  .buttons button:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .buttons .primary:not(:disabled) {
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
