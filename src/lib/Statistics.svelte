<script lang="ts">
  import { onMount } from "svelte";
  import { type DayStats, type Manifest, type SceneStatus } from "./api.ts";
  import { shortCount, wordsByStatus } from "./binder.ts";
  import { axisTicks, bestDay, dailyAverage, finishDate, lastDays, streak } from "./history.ts";

  let {
    manifest,
    counts,
    history,
    today,
    error,
    onSetGoals,
    onClose,
  }: {
    manifest: Manifest;
    counts: Record<string, number>;
    history: Record<string, DayStats>;
    /** `YYYY-MM-DD` */
    today: string;
    /** Why the writing history can't be read or saved, if it can't. */
    error: string;
    onSetGoals: () => void;
    onClose: () => void;
  } = $props();

  const PERIOD = 30;
  /** An average of fewer days says too little to estimate a finish date from. */
  const MIN_DAYS = 7;
  const MAX_YEARS = 20;

  let host: HTMLElement;

  // Takes the focus from the editor underneath, so stray typing can't reach it.
  onMount(() => host.focus({ preventScroll: true }));

  /** A history date as local time; at noon, so clock changes can't shift the day. */
  const toDate = (date: string) => new Date(`${date}T12:00`);
  const longDate = (date: Date) => date.toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
  const shortDate = (date: Date) => date.toLocaleDateString(undefined, { day: "numeric", month: "short" });
  const weekday = (date: Date) => date.toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" });
  const plural = (n: number, noun: string) => `${n.toLocaleString()} ${noun}${n === 1 ? "" : "s"}`;

  const now = $derived(toDate(today));
  const goal = $derived(manifest.dailyGoal);
  const days = $derived(lastDays(history, PERIOD, now));
  const written = $derived(days.filter((d) => d.words > 0).length);
  const average = $derived(dailyAverage(history, PERIOD, now));
  const best = $derived(bestDay(history));
  const goalStreak = $derived(goal ? streak(history, goal, now) : 0);

  const ticks = $derived(
    axisTicks(Math.min(0, ...days.map((d) => d.words)), Math.max(goal ?? 0, ...days.map((d) => d.words))),
  );
  const low = $derived(ticks[0]);
  const span = $derived(ticks[ticks.length - 1] - low);
  /** Height of `words` above the bottom of the chart, in percent. */
  const y = (words: number) => ((words - low) / span) * 100;

  const byStatus = $derived(wordsByStatus(manifest.chapters, counts));
  const total = $derived(byStatus.draft + byStatus.revised + byStatus.final);
  const statuses: SceneStatus[] = ["final", "revised", "draft"];
  const byChapter = $derived(
    manifest.chapters.map(({ id, title, scenes }) => ({
      id,
      title,
      words: scenes.reduce((sum, s) => sum + (counts[s.file] ?? 0), 0),
    })),
  );
  const longest = $derived(Math.max(1, ...byChapter.map((c) => c.words)));

  /** The finish date, or what is missing for one. */
  const finish = $derived.by((): { value: string; note: string } => {
    if (!manifest.wordGoal) return { value: "–", note: "" };
    const left = manifest.wordGoal - total;
    if (left <= 0) return { value: "Goal reached", note: `${plural(manifest.wordGoal, "word")}` };
    const toGo = `${plural(left, "word")} to go`;
    if (average.days < MIN_DAYS) return { value: "–", note: `${toGo}; needs a week of history` };
    const date = finishDate(left, average.words, now);
    if (!date) return { value: "–", note: `${toGo}; no progress in the last ${average.days} days` };
    if (date.getFullYear() - now.getFullYear() > MAX_YEARS) return { value: `Over ${MAX_YEARS} years`, note: `${toGo} at this pace` };
    return { value: longDate(date), note: `${toGo} at this pace` };
  });
</script>

{#snippet tile(label: string, value: string, note: string)}
  <div class="tile">
    <dt>{label}</dt>
    <dd>
      <strong>{value}</strong>
      <span>{note}</span>
    </dd>
  </div>
{/snippet}

{#snippet row(label: string, words: number, max: number, status?: SceneStatus)}
  <li>
    <span class="label" title={label}>{label}</span>
    <span class="track"><span class={["fill", status]} style:width="{max ? (words / max) * 100 : 0}%"></span></span>
    <span class="words">{words.toLocaleString()}</span>
  </li>
{/snippet}

<section class="statistics" aria-label="Statistics" tabindex="-1" bind:this={host}>
  <header class="bar">
    <h2>Statistics</h2>
    <button class="quiet" title="Back to the editor" aria-label="Back to the editor" onclick={onClose}>✕</button>
  </header>

  {#if error}
    <p class="error" role="alert">There is a problem with the writing history, so these figures may be incomplete: {error}</p>
  {/if}

  <dl class="tiles">
    {@render tile(
      "Daily average",
      Math.round(average.words).toLocaleString(),
      average.days ? `words, last ${plural(average.days, "day")}` : "nothing written yet",
    )}
    {@render tile("Best day", best ? best.words.toLocaleString() : "–", best ? `words, ${longDate(toDate(best.date))}` : "")}
    {@render tile(
      "Days written",
      `${written} of ${PERIOD}`,
      goalStreak ? `daily goal met ${plural(goalStreak, "day")} in a row` : "",
    )}
    <div class="tile">
      <dt>Estimated finish</dt>
      <dd>
        <strong>{finish.value}</strong>
        {#if manifest.wordGoal}
          <span>{finish.note}</span>
        {:else}
          <button class="link" onclick={onSetGoals}>Set a project goal</button>
        {/if}
      </dd>
    </div>
  </dl>

  <h3>Words per day, last {PERIOD} days</h3>
  <div class="chart">
    <div class="axis" aria-hidden="true">
      {#each ticks as tick (tick)}
        <span style:bottom="{y(tick)}%">{tick >= 10_000 ? shortCount(tick) : tick.toLocaleString()}</span>
      {/each}
    </div>
    <div class="plot">
      {#each ticks as tick (tick)}
        <div class={["grid", { zero: tick === 0 }]} style:bottom="{y(tick)}%"></div>
      {/each}
      <ol class="days">
        {#each days as { date, words }, i (date)}
          <li class={{ start: i < 4, end: i >= PERIOD - 4 }}>
            {#if words}
              <span
                class={["column", { below: words < 0 }]}
                style:bottom="{y(Math.min(words, 0))}%"
                style:height="{(Math.abs(words) / span) * 100}%"
              ></span>
            {/if}
            {#if (PERIOD - 1 - i) % 7 === 0}
              <span class="date" aria-hidden="true">{shortDate(toDate(date))}</span>
            {/if}
            <span class="tip"><strong>{plural(words, "word")}</strong> {weekday(toDate(date))}</span>
          </li>
        {/each}
      </ol>
      {#if goal}
        <div class="goal" style:bottom="{y(goal)}%"></div>
      {/if}
    </div>
    {#if goal}
      <div class="goal-label">
        <span style:bottom="{y(goal)}%">goal {goal >= 10_000 ? shortCount(goal) : goal.toLocaleString()}</span>
      </div>
    {/if}
  </div>
  <p class="hint">Words typed in Talcum, less those deleted. Imports, restored text and edits in other programs don't count.</p>

  <div class="breakdowns">
    <div>
      <h3>Words by status</h3>
      <ul class="rows">
        {#each statuses as status (status)}
          {@render row(status[0].toUpperCase() + status.slice(1), byStatus[status], total, status)}
        {/each}
      </ul>
    </div>
    <div>
      <h3>Words by chapter</h3>
      {#if byChapter.length}
        <ul class="rows">
          {#each byChapter as { id, title, words } (id)}
            {@render row(title, words, longest)}
          {/each}
        </ul>
      {:else}
        <p class="hint">No chapters yet.</p>
      {/if}
    </div>
  </div>
</section>

<style>
  .statistics {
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
    z-index: 2;
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin: 0 -1.5rem 1rem;
    padding: 0.6rem 1.5rem;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }

  h2,
  h3 {
    margin: 0;
    font-weight: 600;
  }

  h2 {
    font-size: 0.95rem;
  }

  h3 {
    margin-bottom: 0.8rem;
    font-size: 0.85rem;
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

  .error {
    color: #c0392b;
  }

  .hint {
    margin: 0;
    font-size: 0.75rem;
    color: var(--fg-muted);
  }

  /* ---- Figures ---- */

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(11rem, 1fr));
    gap: 0.75rem;
    margin: 0 0 1.75rem;
  }

  .tile {
    padding: 0.7rem 0.85rem;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 6px;
  }

  .tile dt,
  .tile span {
    font-size: 0.75rem;
    color: var(--fg-muted);
  }

  .tile dd {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    margin: 0;
  }

  .tile strong {
    margin: 0.15rem 0;
    font-size: 1.25rem;
    font-weight: 600;
  }

  .link {
    padding: 0;
    font-size: 0.75rem;
    color: var(--accent);
  }

  .link:hover {
    text-decoration: underline;
  }

  /* ---- Words per day ---- */

  .chart {
    display: flex;
    gap: 0.5rem;
    height: 11rem;
    margin-bottom: 2rem; /* room for the dates */
    font-size: 0.7rem;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }

  .axis,
  .goal-label {
    position: relative;
    flex: none;
    width: 2.6rem;
  }

  .goal-label {
    width: 4.2rem;
  }

  .axis span,
  .goal-label span {
    position: absolute;
    right: 0;
    line-height: 1;
    white-space: nowrap;
    transform: translateY(50%);
  }

  .goal-label span {
    right: auto;
    left: 0;
  }

  .plot {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .grid {
    position: absolute;
    left: 0;
    right: 0;
    height: 1px;
    background: var(--border);
  }

  .grid.zero {
    background: var(--fg-muted);
  }

  .goal {
    position: absolute;
    left: 0;
    right: 0;
    border-top: 1.5px dashed var(--fg-muted);
    pointer-events: none;
  }

  ol,
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .days {
    position: absolute;
    inset: 0;
    display: flex;
  }

  /* Full height, so that short columns are easy to point at. */
  .days li {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .days li:hover {
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .column {
    position: absolute;
    left: 50%;
    width: min(1.2rem, 100% - 2px);
    min-height: 1px;
    transform: translateX(-50%);
    background: var(--accent);
    border-radius: 3px 3px 0 0;
  }

  .column.below {
    border-radius: 0 0 3px 3px;
  }

  .date {
    position: absolute;
    top: calc(100% + 0.45rem);
    left: 50%;
    transform: translateX(-50%);
    white-space: nowrap;
  }

  /* Invisible rather than removed, so screen readers can go through the days. */
  .tip {
    position: absolute;
    z-index: 1;
    bottom: calc(100% + 0.2rem);
    left: 50%;
    transform: translateX(-50%);
    padding: 0.25rem 0.5rem;
    white-space: nowrap;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 4px;
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.15);
    opacity: 0;
    pointer-events: none;
  }

  .tip strong {
    color: var(--fg);
  }

  .start .tip {
    left: 0;
    transform: none;
  }

  .end .tip {
    left: auto;
    right: 0;
    transform: none;
  }

  li:hover > .tip {
    opacity: 1;
  }

  /* ---- Words by status and chapter ---- */

  .breakdowns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(18rem, 1fr));
    gap: 1.75rem 2.5rem;
    margin-top: 1.75rem;
  }

  .rows li {
    display: grid;
    grid-template-columns: minmax(0, 9rem) minmax(3rem, 1fr) 4rem;
    align-items: center;
    gap: 0.6rem;
    height: 1.6rem;
  }

  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .words {
    text-align: right;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }

  .fill {
    display: block;
    height: 0.5rem;
    background: var(--accent);
    border-radius: 0 3px 3px 0;
  }

  .fill.draft {
    background: var(--fg-muted);
  }

  .fill.revised {
    background: var(--status-revised);
  }

  .fill.final {
    background: var(--status-final);
  }
</style>
