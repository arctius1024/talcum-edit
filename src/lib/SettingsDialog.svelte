<script lang="ts">
  import { onMount } from "svelte";
  import type { Settings, SpellLanguages } from "./api.ts";
  import { DEFAULT_SETTINGS, FONT_PRESETS, FONT_SIZE, LINE_WIDTH, THEMES, normalize } from "./settings.ts";
  import { FOCUS_UNITS } from "./focusMode.ts";

  let {
    settings,
    spell,
    dictionary,
    onUpdate,
    onDictionaryChange,
    onClose,
  }: {
    settings: Settings;
    /** Installed spellcheck languages, or null while unknown. */
    spell: SpellLanguages | null;
    /** The project's custom dictionary. */
    dictionary: string[];
    /** Applied live; the parent persists it. */
    onUpdate: (patch: Partial<Settings>) => void;
    onDictionaryChange: (words: string[]) => void;
    onClose: () => void;
  } = $props();

  const s = $derived(normalize(settings));
  const isCustomFont = $derived(!(s.font in FONT_PRESETS));
  // svelte-ignore state_referenced_locally
  let customFont = $state(isCustomFont ? s.font : "");
  let panel: HTMLDivElement;

  // True while "Custom…" is chosen but no name is entered yet (the font stays on the old preset).
  let pickingCustom = $state(false);
  const showCustom = $derived(isCustomFont || pickingCustom);

  function chooseFont(value: string) {
    pickingCustom = value === "custom";
    if (value !== "custom") onUpdate({ font: value });
    else if (customFont.trim()) onUpdate({ font: customFont.trim() });
  }

  /** Installed languages, plus the current one if it isn't installed. */
  const languages = $derived.by(() => {
    const available = spell?.available ?? [];
    return s.language && !available.includes(s.language) ? [s.language, ...available] : available;
  });

  let dictionaryDraft = $state("");
  // Seeds the draft, and shows the normalised list (sorted, deduped) once the parent has saved it.
  $effect.pre(() => {
    dictionaryDraft = dictionary.join("\n");
  });

  function commitDictionary() {
    if (dictionaryDraft !== dictionary.join("\n")) onDictionaryChange(dictionaryDraft.split("\n"));
  }

  /** Closes, first saving dictionary edits that haven't been committed by a blur. */
  function close() {
    commitDictionary();
    onClose();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    }
  }

  onMount(() => panel.querySelector<HTMLElement>("input, select")?.focus());
</script>

<svelte:window onkeydown={onKeydown} />

{#snippet segmented(
  legend: string,
  name: string,
  options: readonly string[],
  current: string,
  choose: (value: string) => void,
)}
  <fieldset>
    <legend>{legend}</legend>
    <div class="segmented">
      {#each options as option (option)}
        <label class={{ on: current === option }}>
          <input type="radio" {name} value={option} checked={current === option} onchange={() => choose(option)} />
          {option[0].toUpperCase() + option.slice(1)}
        </label>
      {/each}
    </div>
  </fieldset>
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="settings-title" bind:this={panel}>
    <header>
      <h2 id="settings-title">Project settings</h2>
      <button class="close" title="Close (Esc)" onclick={close}>✕</button>
    </header>

    {@render segmented("Theme", "theme", THEMES, s.theme, (theme) => onUpdate({ theme }))}

    <label class="field">
      Font
      <select value={showCustom ? "custom" : s.font} onchange={(e) => chooseFont(e.currentTarget.value)}>
        {#each Object.entries(FONT_PRESETS) as [value, { label }] (value)}
          <option {value}>{label}</option>
        {/each}
        <option value="custom">Custom…</option>
      </select>
    </label>
    {#if showCustom}
      <label class="field">
        Font family name
        <input
          bind:value={customFont}
          placeholder="e.g. Cormorant Garamond"
          oninput={() => customFont.trim() && onUpdate({ font: customFont.trim() })}
        />
      </label>
    {/if}

    <label class="field">
      <span class="row">Text size <span class="value">{s.fontSize}px</span></span>
      <input
        type="range"
        min={FONT_SIZE.min}
        max={FONT_SIZE.max}
        value={s.fontSize}
        oninput={(e) => onUpdate({ fontSize: e.currentTarget.valueAsNumber })}
      />
    </label>

    <label class="field">
      <span class="row">Line width <span class="value">{s.lineWidth}em</span></span>
      <input
        type="range"
        min={LINE_WIDTH.min}
        max={LINE_WIDTH.max}
        value={s.lineWidth}
        oninput={(e) => onUpdate({ lineWidth: e.currentTarget.valueAsNumber })}
      />
    </label>

    <label class="check">
      <input type="checkbox" checked={s.livePreview} onchange={(e) => onUpdate({ livePreview: e.currentTarget.checked })} />
      <span>
        Live preview
        <small>Hide markdown syntax except on the line you're editing</small>
      </span>
    </label>

    <label class="check">
      <input type="checkbox" checked={s.sceneHeading} onchange={(e) => onUpdate({ sceneHeading: e.currentTarget.checked })} />
      <span>
        Scene heading
        <small>Show the title above the text, and a button for the next scene below it</small>
      </span>
    </label>

    {@render segmented("Focus mode keeps undimmed", "focus-unit", FOCUS_UNITS, s.focusUnit, (focusUnit) =>
      onUpdate({ focusUnit }),
    )}

    {#if spell?.perProject !== false}
      <label class="field">
        Spellcheck language
        <select value={s.language} onchange={(e) => onUpdate({ language: e.currentTarget.value })}>
          <option value="">System default{spell ? ` (${spell.system})` : ""}</option>
          {#each languages as language (language)}
            <option value={language}>
              {language}{spell?.available.includes(language) ? "" : " (not installed)"}
            </option>
          {/each}
        </select>
      </label>

      <label class="field">
        <span class="row">Project dictionary <span class="value">{dictionary.length.toLocaleString()} words</span></span>
        <textarea
          rows="4"
          bind:value={dictionaryDraft}
          placeholder="Character and place names, one per line"
          spellcheck="false"
          onblur={commitDictionary}
        ></textarea>
      </label>
    {:else}
      <p class="hint">Spelling is checked by the system, with its languages and learned words.</p>
    {/if}

    <footer>
      <button
        onclick={() => {
          pickingCustom = false;
          customFont = "";
          onUpdate({ ...DEFAULT_SETTINGS });
        }}
      >
        Reset to defaults
      </button>
      <button class="primary" onclick={close}>Done</button>
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 20;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.25);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    width: 22rem;
    padding: 1rem 1.1rem;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 0.2);
    font-size: 0.85rem;
  }

  header {
    display: flex;
    align-items: center;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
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

  fieldset {
    border: none;
    margin: 0;
    padding: 0;
  }

  legend,
  .field {
    color: var(--fg-muted);
  }

  legend {
    padding: 0;
    margin-bottom: 0.3rem;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .row {
    display: flex;
    justify-content: space-between;
  }

  .value {
    color: var(--fg);
    font-variant-numeric: tabular-nums;
  }

  .segmented {
    display: flex;
    border: 1px solid var(--border);
    border-radius: 5px;
    overflow: hidden;
  }

  .segmented label {
    flex: 1;
    text-align: center;
    padding: 0.3rem 0;
    color: var(--fg);
    cursor: pointer;
  }

  .segmented label + label {
    border-left: 1px solid var(--border);
  }

  .segmented label.on {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--accent);
  }

  .segmented label:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  .segmented input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  textarea {
    resize: vertical;
    font-family: var(--font-mono);
    font-size: 0.8rem;
  }

  select,
  textarea,
  input:not([type]) {
    color: var(--fg);
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.3rem 0.4rem;
    font: inherit;
  }

  select:focus,
  textarea:focus,
  input:not([type]):focus {
    outline: none;
    border-color: var(--accent);
  }

  .check {
    display: flex;
    gap: 0.5rem;
    align-items: flex-start;
    cursor: pointer;
  }

  .check small {
    display: block;
    color: var(--fg-muted);
  }

  input[type="range"],
  input[type="checkbox"] {
    accent-color: var(--accent);
  }

  footer {
    display: flex;
    justify-content: space-between;
    padding-top: 0.3rem;
  }

  footer button {
    padding: 0.3rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: 4px;
  }

  footer .primary {
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
