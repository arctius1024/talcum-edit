<script module lang="ts">
  export interface Goals {
    wordGoal: number | null;
    dailyGoal: number | null;
    sessionGoal: number | null;
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";

  let {
    goals,
    weekWords,
    streak,
    onSave,
    onClose,
  }: {
    goals: Goals;
    /** Net words over the last 7 days. */
    weekWords: number;
    /** Days in a row meeting the daily goal, or null without one. */
    streak: number | null;
    onSave: (goals: Goals) => void;
    onClose: () => void;
  } = $props();

  const fields: { key: keyof Goals; label: string; placeholder: string }[] = [
    { key: "sessionGoal", label: "Session goal", placeholder: "e.g. 500" },
    { key: "dailyGoal", label: "Daily goal", placeholder: "e.g. 1000" },
    { key: "wordGoal", label: "Project goal", placeholder: "e.g. 80000" },
  ];

  const show = (n: number | null) => (n === null ? "" : String(n));
  // svelte-ignore state_referenced_locally
  let drafts = $state<Record<keyof Goals, string>>({
    wordGoal: show(goals.wordGoal),
    dailyGoal: show(goals.dailyGoal),
    sessionGoal: show(goals.sessionGoal),
  });
  let panel: HTMLFormElement;

  /** Parses a draft as a positive whole number; blank or zero means no goal. */
  function parse(draft: string): number | null | undefined {
    const text = draft.trim().replace(/[,_\s]/g, "");
    if (text === "" || /^0+$/.test(text)) return null;
    if (!/^\d+$/.test(text)) return undefined;
    const n = Number(text);
    return n <= 4_294_967_295 ? n : undefined; // Rust side is u32
  }

  const parsed = $derived({
    wordGoal: parse(drafts.wordGoal),
    dailyGoal: parse(drafts.dailyGoal),
    sessionGoal: parse(drafts.sessionGoal),
  });
  const valid = $derived(Object.values(parsed).every((v) => v !== undefined));

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (valid) onSave(parsed as Goals);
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
  {#each fields as { key, label, placeholder } (key)}
    <label>
      {label}
      <input
        bind:value={drafts[key]}
        inputmode="numeric"
        {placeholder}
        aria-invalid={parsed[key] === undefined}
      />
    </label>
  {/each}
  <p class="hint">Leave blank for no goal.</p>

  <dl class="stats">
    <dt>Last 7 days</dt>
    <dd>{weekWords.toLocaleString()} words</dd>
    {#if streak !== null}
      <dt>Daily goal streak</dt>
      <dd>{streak} day{streak === 1 ? "" : "s"}</dd>
    {/if}
  </dl>

  <div class="buttons">
    <button type="button" onclick={onClose}>Cancel</button>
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

  .hint {
    margin: -0.2rem 0 0;
    color: var(--fg-muted);
  }

  .stats {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.2rem 0.5rem;
    margin: 0;
    padding-top: 0.6rem;
    border-top: 1px solid var(--border);
    font-variant-numeric: tabular-nums;
  }

  .stats dt {
    color: var(--fg-muted);
  }

  .stats dd {
    margin: 0;
    text-align: right;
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
