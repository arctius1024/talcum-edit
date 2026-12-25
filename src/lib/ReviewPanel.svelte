<script module lang="ts">
  import type { Finding } from "./api.ts";

  /** A review being made. */
  export interface RunningReview {
    id: string;
    /** Scene file. */
    file: string;
    title: string;
    /** In unix ms. */
    started: number;
    findings: Finding[];
  }
</script>

<script lang="ts">
  import type { AiConfig, Dismissal, Review } from "./api.ts";
  import {
    CATEGORY_LABELS,
    dismissalOf,
    formatElapsed,
    isLocalAddress,
    quoteFinder,
    sameDismissal,
  } from "./reviews.ts";
  import { formatTime } from "./snapshots.ts";

  let {
    config,
    file,
    title,
    words,
    ready,
    text,
    review,
    running,
    error,
    dismissed,
    onReview,
    onCancel,
    onShow,
    onDismiss,
    onSetUp,
  }: {
    config: AiConfig | null;
    file: string;
    title: string;
    words: number;
    /** Whether reviews can be kept, and so made. */
    ready: boolean;
    /** The scene's current text, for telling which findings still apply. */
    text: string;
    /** The scene's latest review. */
    review: Review | null;
    /** The review being made, possibly of another scene. */
    running: RunningReview | null;
    error: string;
    dismissed: Dismissal[];
    onReview: (quick: boolean) => void;
    onCancel: () => void;
    /** Selects a quoted passage in the editor. */
    onShow: (quote: string) => void;
    onDismiss: (dismissal: Dismissal, dismiss: boolean) => void;
    onSetUp: () => void;
  } = $props();

  const QUICK_KEY = "talcum.quickReview";
  let quick = $state(localStorage.getItem(QUICK_KEY) === "true");
  let showDismissed = $state(false);
  let now = $state(Date.now());

  const here = $derived(running?.file === file ? running : null);
  const host = $derived(config?.url ? new URL(config.url).host : "");
  const find = $derived(quoteFinder(text));
  const items = $derived(
    (here ? here.findings : (review?.findings ?? [])).map((finding) => {
      const dismissal = dismissalOf(file, finding);
      return {
        finding,
        dismissal,
        dismissed: dismissed.some((d) => sameDismissal(d, dismissal)),
        found: !!find(finding.quote),
        relatedFound: !!finding.relatedQuote && !!find(finding.relatedQuote),
      };
    }),
  );
  const open = $derived(items.filter((i) => !i.dismissed));
  const hidden = $derived(items.filter((i) => i.dismissed));
  /** By category, in the order of `CATEGORY_LABELS`. */
  const groups = $derived(
    Object.entries(CATEGORY_LABELS)
      .map(([category, label]) => ({ label, items: open.filter((i) => i.finding.category === category) }))
      .filter((g) => g.items.length),
  );

  $effect(() => {
    if (!running) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  function setQuick(value: boolean) {
    quick = value;
    localStorage.setItem(QUICK_KEY, String(value));
  }
</script>

{#snippet card({ finding, ...item }: (typeof items)[number])}
  <li class={["finding", { stale: !item.found && !finding.unverified && finding.quote }]}>
    {#if finding.quote}<blockquote>{finding.quote}</blockquote>{/if}
    <p>{finding.explanation}</p>
    {#if finding.relatedQuote}<blockquote>{finding.relatedQuote}</blockquote>{/if}
    {#if finding.unverified}
      <p class="note">Quotes a passage that isn't in the scene, so it may be mistaken.</p>
    {:else if finding.quote && !item.found}
      <p class="note">This passage has changed since the review.</p>
    {/if}
    <div class="actions">
      {#if item.found}<button onclick={() => onShow(finding.quote)}>Go to passage</button>{/if}
      {#if item.relatedFound}<button onclick={() => onShow(finding.relatedQuote!)}>Other passage</button>{/if}
      {#if !here}
        <button class="dismiss" onclick={() => onDismiss(item.dismissal, !item.dismissed)}>
          {item.dismissed ? "Bring back" : "Dismiss"}
        </button>
      {/if}
    </div>
  </li>
{/snippet}

<section class="review" aria-label="AI review">
  <h2>{title}</h2>

  {#if !config?.url}
    <p>
      Talcum can ask an AI model to look for contradictions, point-of-view slips and language problems in a scene. It
      only comments; it never changes your text.
    </p>
    <p>Nothing is sent anywhere until you choose a server, which can be one on your own computer, and ask for a review.</p>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button class="action primary" onclick={onSetUp}>Set up…</button>
  {:else}
    {#if running}
      <div class="row">
        <span class="grow" role="status">
          {#if here}Reviewing…{:else}Reviewing “{running.title}”…{/if}
          {formatElapsed(now - running.started)}
        </span>
        <button class="action" onclick={onCancel}>Cancel</button>
      </div>
      <p class="note">This can take a few minutes. You can keep writing.</p>
    {:else}
      <div class="row">
        <button class="action primary" disabled={!words || !ready} onclick={() => onReview(quick)}>
          {review ? "Review again" : "Review scene"}
        </button>
        <select
          aria-label="Thoroughness"
          title="Quick is faster but misses subtler problems"
          value={quick ? "quick" : "thorough"}
          onchange={(e) => setQuick(e.currentTarget.value === "quick")}
        >
          <option value="thorough">Thorough</option>
          <option value="quick">Quick</option>
        </select>
        <button class="action" title="AI review settings" onclick={onSetUp}>Settings…</button>
      </div>
      <p class="note">
        Sends this scene ({words.toLocaleString()} words), its title, POV and synopsis to {host}{isLocalAddress(config.url)
          ? ""
          : ", which is outside your network"}.
      </p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    {#each groups as group (group.label)}
      <h3>{group.label} <span class="count">{group.items.length}</span></h3>
      <ul>
        {#each group.items as item, i (i)}{@render card(item)}{/each}
      </ul>
    {/each}

    {#if review && !here}
      {#if !open.length}
        <p>{hidden.length ? "Nothing left to look at." : "The review found nothing to mention."}</p>
      {/if}
      {#if hidden.length}
        <button class="link" aria-expanded={showDismissed} onclick={() => (showDismissed = !showDismissed)}>
          {showDismissed ? "Hide" : "Show"} {hidden.length} dismissed
        </button>
        {#if showDismissed}
          <ul>
            {#each hidden as item, i (i)}{@render card(item)}{/each}
          </ul>
        {/if}
      {/if}
      <p class="note">
        {review.quick ? "Quick" : "Thorough"} review, {formatTime(review.created)}, by {review.model}. It can miss things
        and be wrong.
      </p>
    {/if}
  {/if}
</section>

<style>
  .review {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 1rem 0.9rem;
    font-size: 0.8rem;
  }

  .review > :global(*) {
    flex-shrink: 0;
  }

  h2,
  h3,
  p,
  ul,
  blockquote {
    margin: 0;
    padding: 0;
  }

  h2 {
    font-size: 1rem;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  h3 {
    margin-top: 0.4rem;
    font-size: 0.8rem;
    font-weight: 600;
  }

  p {
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .count,
  .note {
    color: var(--fg-muted);
    font-weight: 400;
  }

  .note {
    font-size: 0.75rem;
  }

  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .grow {
    flex: 1;
    font-variant-numeric: tabular-nums;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    list-style: none;
  }

  .finding {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.6rem;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 6px;
  }

  .stale > :not(.actions) {
    opacity: 0.55;
  }

  blockquote {
    padding-left: 0.5rem;
    border-left: 2px solid var(--accent);
    font-family: var(--font-prose);
    line-height: 1.45;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.7rem;
  }

  .actions button,
  .link {
    align-self: flex-start;
    padding: 0;
    color: var(--accent);
  }

  .actions .dismiss {
    margin-left: auto;
    color: var(--fg-muted);
  }

  .actions button:hover,
  .link:hover {
    text-decoration: underline;
  }

  select,
  .action {
    padding: 0.25rem 0.6rem;
    color: var(--fg);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 5px;
    font: inherit;
  }

  .action {
    align-self: flex-start;
  }

  .action:disabled {
    opacity: 0.5;
  }

  .primary:not(:disabled) {
    color: var(--bg);
    background: var(--accent);
    border-color: var(--accent);
  }

  .error {
    color: #c0392b;
  }
</style>
