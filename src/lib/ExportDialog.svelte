<script lang="ts">
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import * as api from "./api.ts";
  import { EXPORT_FORMATS, LINE_BREAKS, SCENE_BREAKS, includedScenes } from "./export.ts";

  let {
    chapters,
    counts,
    options,
    busy,
    result,
    error,
    onUpdate,
    onExport,
    onClose,
  }: {
    chapters: api.Chapter[];
    /** Word count per scene file. */
    counts: Record<string, number>;
    options: api.ExportOptions;
    busy: boolean;
    /** The last export made since the dialog opened. */
    result: api.ExportResult | null;
    error: string;
    onUpdate: (patch: Partial<api.ExportOptions>) => void;
    /** Asks where to save, then exports. */
    onExport: () => void;
    onClose: () => void;
  } = $props();

  let tools = $state<api.ExportTools | null>(null);
  let revealError = $state("");
  let panel: HTMLDivElement;

  const excluded = $derived(new Set(options.excluded));
  const included = $derived(includedScenes(chapters, options.excluded));
  const words = $derived(included.reduce((n, s) => n + (counts[s.file] ?? 0), 0));
  const anyChapter = $derived(
    chapters.some((c) => !excluded.has(c.id) && (!c.scenes.length || c.scenes.some((s) => !excluded.has(s.id)))),
  );
  const paged = $derived(options.format === "docx" || options.format === "pdf");
  const sceneBreaks = $derived(
    SCENE_BREAKS.some((b) => b.value === options.sceneBreak)
      ? SCENE_BREAKS
      : [...SCENE_BREAKS, { value: options.sceneBreak, label: options.sceneBreak }],
  );
  /** What has to be installed for the chosen format, or "". */
  const missing = $derived.by(() => {
    if (!tools || options.format === "markdown") return "";
    const names = [!tools.pandoc && "Pandoc", options.format === "pdf" && !tools.libreoffice && "LibreOffice"].filter(Boolean);
    return names.join(" and ");
  });

  function toggle(id: string, include: boolean) {
    const others = options.excluded.filter((x) => x !== id);
    onUpdate({ excluded: include ? others : [...others, id] });
  }

  async function reveal(path: string) {
    try {
      revealError = "";
      await revealItemInDir(path);
    } catch (e) {
      revealError = String(e);
    }
  }

  const plural = (n: number, what: string) => `${n.toLocaleString()} ${what}${n === 1 ? "" : "s"}`;

  function leftOut({ comments, embeds }: api.ExportResult) {
    const parts = [comments && plural(comments, "comment"), embeds && plural(embeds, "embedded file or web image")];
    return parts.filter(Boolean).join(" and ");
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && !busy) {
      e.preventDefault();
      onClose();
    }
  }

  /** Looks again when the window regains focus, in case something was just installed. */
  function findTools() {
    api.exportTools().then(
      (t) => (tools = t),
      (e) => console.warn("export:", e),
    );
  }

  $effect(() => {
    findTools();
    panel.querySelector<HTMLElement>("select")?.focus();
  });
</script>

<svelte:window onkeydown={onKeydown} onfocus={findTools} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && !busy && onClose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="export-title" bind:this={panel}>
    <header>
      <h2 id="export-title">Export manuscript</h2>
      <button class="close" title="Close (Esc)" disabled={busy} onclick={onClose}>✕</button>
    </header>

    <div class="columns" inert={busy}>
      <div class="options">
        <label>
          <span class="label">Format</span>
          <select value={options.format} onchange={(e) => onUpdate({ format: e.currentTarget.value })}>
            {#each EXPORT_FORMATS as { value, label } (value)}
              <option {value}>{label}</option>
            {/each}
          </select>
        </label>
        {#if missing}
          <p class="warn">This format needs {missing}, which {missing.includes(" and ") ? "aren't" : "isn't"} installed.</p>
        {/if}
        <label>
          <span class="label">Author</span>
          <input value={options.author} oninput={(e) => onUpdate({ author: e.currentTarget.value })} />
        </label>
        <label class="check">
          <input
            type="checkbox"
            checked={options.titlePage}
            onchange={(e) => onUpdate({ titlePage: e.currentTarget.checked })}
          />
          {options.format === "markdown" ? "Title and author at the top" : "Title page"}
        </label>
        {#if paged && options.titlePage}
          <label class="tall">
            <span class="label">Contact details</span>
            <textarea
              rows="3"
              placeholder="Address, email, agent… for the title page"
              value={options.contact}
              oninput={(e) => onUpdate({ contact: e.currentTarget.value })}
            ></textarea>
          </label>
        {/if}
        <label class="tall">
          <span class="label">Before the first chapter</span>
          <textarea
            rows="3"
            placeholder="Dedication, epigraph… (markdown)"
            value={options.frontMatter}
            oninput={(e) => onUpdate({ frontMatter: e.currentTarget.value })}
          ></textarea>
        </label>
        <label>
          <span class="label">Between scenes</span>
          <select
            value={options.sceneBreak}
            disabled={options.sceneTitles}
            onchange={(e) => onUpdate({ sceneBreak: e.currentTarget.value })}
          >
            {#each sceneBreaks as { value, label } (value)}
              <option {value}>{label}</option>
            {/each}
          </select>
        </label>
        <label class="check">
          <input
            type="checkbox"
            checked={options.sceneTitles}
            onchange={(e) => onUpdate({ sceneTitles: e.currentTarget.checked })}
          />
          Show scene titles instead
        </label>
        <label title="What a single Enter within a paragraph becomes. An empty line always starts a new paragraph.">
          <span class="label">Single line breaks</span>
          <select value={options.lineBreaks} onchange={(e) => onUpdate({ lineBreaks: e.currentTarget.value })}>
            {#each LINE_BREAKS as { value, label } (value)}
              <option {value}>{label}</option>
            {/each}
          </select>
        </label>
        {#if paged}
          <label>
            <span class="label">Paper</span>
            <select value={options.paper} onchange={(e) => onUpdate({ paper: e.currentTarget.value })}>
              <option value="letter">US Letter</option>
              <option value="a4">A4</option>
            </select>
          </label>
        {/if}
        {#if options.format !== "markdown"}
          <label class="check" title="Turns &quot;straight&quot; quotes curly, -- and --- into dashes, and ... into an ellipsis">
            <input
              type="checkbox"
              checked={options.smartQuotes}
              onchange={(e) => onUpdate({ smartQuotes: e.currentTarget.checked })}
            />
            Curly quotes and dashes
          </label>
        {/if}
      </div>

      <div class="contents">
        <div class="contents-head">
          <span>{plural(included.length, "scene")} · {plural(words, "word")}</span>
          <button class="link" disabled={!options.excluded.length} onclick={() => onUpdate({ excluded: [] })}>
            Include all
          </button>
        </div>
        <ul>
          {#each chapters as chapter (chapter.id)}
            <li>
              <label class="check chapter">
                <input type="checkbox" checked={!excluded.has(chapter.id)} onchange={(e) => toggle(chapter.id, e.currentTarget.checked)} />
                <span class="title">{chapter.title}</span>
              </label>
              {#if chapter.scenes.length > 1}
                <ul>
                  {#each chapter.scenes as scene (scene.id)}
                    <li>
                      <label class={["check", { off: excluded.has(chapter.id) }]}>
                        <input
                          type="checkbox"
                          disabled={excluded.has(chapter.id)}
                          checked={!excluded.has(scene.id)}
                          onchange={(e) => toggle(scene.id, e.currentTarget.checked)}
                        />
                        <span class="title">{scene.title}</span>
                        <span class="words">{(counts[scene.file] ?? 0).toLocaleString()}</span>
                      </label>
                    </li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      </div>
    </div>

    <footer>
      <div class="result" role="status">
        {#if error || revealError}
          <span class="error">{error || revealError}</span>
        {:else if busy}
          Exporting…
        {:else if result}
          <span class="path" title={result.path}>
            Exported {plural(result.words, "word")} to {result.path.split(/[\\/]/).pop()}.
          </span>
          <button class="link" onclick={() => reveal(result.path)}>Show in folder</button>
          {#if leftOut(result)}<div class="meta">Left out: {leftOut(result)}.</div>{/if}
          {#each result.warnings as warning, i (i)}<div class="warn">{warning}</div>{/each}
        {/if}
      </div>
      <button class="action primary" disabled={busy || !!missing || !anyChapter} onclick={onExport}>Export…</button>
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.25);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
    width: min(50rem, 94vw);
    max-height: 88vh;
    padding: 1rem 1.1rem;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 0.2);
    font-size: 0.85rem;
  }

  header,
  footer {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
  }

  p {
    margin: 0;
  }

  .close {
    color: var(--fg-muted);
    padding: 0.1rem 0.3rem;
    border-radius: 3px;
  }

  .close:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 10%, transparent);
  }

  .columns {
    display: grid;
    grid-template-columns: 1.1fr 1fr;
    gap: 1.1rem;
    min-height: 0;
    flex: 1;
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
    overflow-y: auto;
  }

  .options label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .options label.tall {
    flex-direction: column;
    align-items: stretch;
    gap: 0.25rem;
  }

  .label {
    width: 8rem;
    flex-shrink: 0;
    color: var(--fg-muted);
  }

  .tall .label {
    width: auto;
  }

  select,
  textarea,
  .options input:not([type="checkbox"]) {
    flex: 1;
    min-width: 0;
    color: var(--fg);
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.3rem 0.4rem;
    font: inherit;
  }

  textarea {
    flex: none;
    resize: vertical;
  }

  select:disabled {
    opacity: 0.5;
  }

  input[type="checkbox"] {
    accent-color: var(--accent);
    margin: 0;
  }

  .contents {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    min-height: 0;
  }

  .contents-head {
    display: flex;
    justify-content: space-between;
    color: var(--fg-muted);
  }

  .contents ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .contents > ul {
    flex: 1;
    min-height: 8rem;
    overflow-y: auto;
    padding: 0.4rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--bg-panel);
  }

  .contents ul ul {
    padding-left: 1.3rem;
  }

  .contents .check {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.12rem 0;
  }

  .chapter {
    font-weight: 600;
  }

  .off {
    opacity: 0.5;
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .words {
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }

  .result {
    flex: 1;
    min-width: 0;
    max-height: 7rem;
    overflow-y: auto;
    overflow-wrap: anywhere;
  }

  .meta {
    color: var(--fg-muted);
  }

  .warn {
    color: var(--accent);
  }

  .error {
    color: #c0392b;
  }

  .link {
    padding: 0;
    color: var(--accent);
    text-decoration: underline;
  }

  .link:disabled {
    visibility: hidden;
  }

  .action {
    flex-shrink: 0;
    padding: 0.25rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--bg-panel);
  }

  .action:disabled {
    opacity: 0.5;
  }

  .primary:not(:disabled) {
    color: var(--bg);
    background: var(--accent);
    border-color: var(--accent);
  }
</style>
