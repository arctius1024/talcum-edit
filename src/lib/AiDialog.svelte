<script lang="ts">
  import * as api from "./api.ts";
  import { isLocalAddress } from "./reviews.ts";

  let {
    config,
    onSave,
    onClose,
  }: {
    config: api.AiConfig | null;
    onSave: (config: api.AiConfig) => void;
    onClose: () => void;
  } = $props();

  // The dialog edits a copy; nothing applies until it is saved.
  // svelte-ignore state_referenced_locally
  const initial = config;
  let url = $state(initial?.url ?? "");
  let model = $state(initial?.model ?? "");
  let contextLength = $state<number | null>(initial?.contextLength || 32768);
  /** A new key, "" to remove the stored one, or null to leave it. */
  let key = $state<string | null>(null);
  let models = $state<api.AiConnection["models"]>([]);
  let status = $state("");
  let error = $state("");
  let busy = $state(false);
  let panel: HTMLDivElement;

  const keyStored = $derived(!!initial?.hasKey && key === null && url === initial.url);
  const exposed = $derived(/^http:/i.test(url.trim()) && URL.canParse(url.trim()) && !isLocalAddress(url.trim()));

  async function run(action: () => Promise<void>) {
    busy = true;
    error = status = "";
    try {
      await action();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const test = () =>
    run(async () => {
      const found = await api.testAi(url, key);
      url = found.url;
      models = found.models;
      if (!models.length) {
        status = "Connected, but the server lists no models. Enter the model's name.";
        return;
      }
      if (!models.some((m) => m.id === model)) model = models[0].id;
      const known = useKnownLength();
      status =
        `Connected: ${models.length} model${models.length === 1 ? "" : "s"}.` +
        (known ? "" : " The server doesn't say how long its context is, so check that below.");
    });

  /** Fills in the context length if the server reported it for the chosen model. */
  function useKnownLength() {
    const length = models.find((m) => m.id === model)?.contextLength;
    if (length) contextLength = length;
    return !!length;
  }

  const save = () =>
    run(async () => {
      onSave(await api.saveAiConfig(url, model, Math.floor(contextLength ?? 0), key));
      onClose();
    });

  const turnOff = () =>
    run(async () => {
      onSave(await api.saveAiConfig("", "", 0, null));
      onClose();
    });

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  }

  $effect(() => panel.querySelector<HTMLElement>("input")?.focus());
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="ai-title" bind:this={panel}>
    <header>
      <h2 id="ai-title">AI review settings</h2>
      <button class="close" title="Close (Esc)" onclick={onClose}>✕</button>
    </header>

    <form
      onsubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <p>
        Works with servers that offer an OpenAI-compatible API, such as Ollama, llama.cpp or vLLM on your own computer, or
        a hosted service. These settings apply to all projects.
      </p>
      <label>
        <span>Address</span>
        <input bind:value={url} placeholder="http://localhost:11434" spellcheck="false" oninput={() => (models = [])} />
        <button type="button" class="action" disabled={busy || !url.trim()} onclick={test}>Test connection</button>
      </label>
      {#if exposed}
        <p class="warning">This address isn't encrypted, so others on the way could read what you send. Use https if you can.</p>
      {/if}
      <label>
        <span>API key</span>
        <input
          type="password"
          autocomplete="off"
          placeholder={keyStored ? "Stored in the system keyring" : "Only if the server needs one"}
          value={key ?? ""}
          oninput={(e) => (key = e.currentTarget.value || null)}
        />
        {#if keyStored}
          <button type="button" class="action" onclick={() => (key = "")}>Remove</button>
        {/if}
      </label>
      <label>
        <span>Model</span>
        <input bind:value={model} list="ai-models" spellcheck="false" onchange={useKnownLength} />
        <datalist id="ai-models">
          {#each models as m (m.id)}<option value={m.id}></option>{/each}
        </datalist>
      </label>
      <label>
        <span>Context length</span>
        <input class="number" type="number" min="2048" step="1" bind:value={contextLength} />
        <span class="unit">tokens, for the text and the reply together</span>
      </label>

      <footer>
        <span class={["result", { error }]} role="status">{error || (busy ? "Working…" : status)}</span>
        {#if initial?.url}
          <button type="button" class="action" disabled={busy} onclick={turnOff}>Turn off</button>
        {/if}
        <button class="action primary" disabled={busy || !url.trim() || !model.trim()}>Save</button>
      </footer>
    </form>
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

  .dialog,
  form {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
  }

  .dialog {
    width: min(36rem, 94vw);
    max-height: 80vh;
    overflow-y: auto;
    padding: 1rem 1.1rem;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 0.2);
    font-size: 0.85rem;
  }

  header,
  footer,
  label {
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
    line-height: 1.5;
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

  label > span:first-child {
    width: 7rem;
    flex-shrink: 0;
    color: var(--fg-muted);
  }

  input {
    flex: 1;
    min-width: 0;
    padding: 0.3rem 0.4rem;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 4px;
  }

  input:focus {
    outline: none;
    border-color: var(--accent);
  }

  .number {
    flex: none;
    width: 7rem;
  }

  .unit {
    color: var(--fg-muted);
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

  .result {
    flex: 1;
    overflow-wrap: anywhere;
  }

  .error,
  .warning {
    color: #c0392b;
  }
</style>
