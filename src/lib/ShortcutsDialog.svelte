<script lang="ts">
  import { SHORTCUTS, type Shortcut } from "./shortcuts.ts";

  let { onClose }: { onClose: () => void } = $props();

  const groups = Object.entries(
    SHORTCUTS.reduce<Record<string, Shortcut[]>>((acc, s) => {
      (acc[s.group] ??= []).push(s);
      return acc;
    }, {}),
  );

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="shortcuts-title">
    <header>
      <h2 id="shortcuts-title">Keyboard shortcuts</h2>
      <button class="close" title="Close (Esc)" onclick={onClose}>✕</button>
    </header>
    <div class="groups">
      {#each groups as [group, shortcuts] (group)}
        <section>
          <h3>{group}</h3>
          <dl>
            {#each shortcuts as s (s.keys)}
              <dt>
                {#each s.keys.split(" / ") as alt, i (alt)}
                  {#if i > 0}<span class="or">or</span>{/if}<kbd>{alt}</kbd>
                {/each}
              </dt>
              <dd>{s.description}</dd>
            {/each}
          </dl>
        </section>
      {/each}
    </div>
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
    gap: 0.6rem;
    width: min(38rem, 92vw);
    max-height: 88vh;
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

  /* One grid for all groups, so the description column lines up throughout. */
  .groups {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.3rem 1rem;
    overflow-y: auto;
  }

  section,
  dl {
    display: contents;
  }

  h3 {
    grid-column: 1 / -1;
    margin: 0.5rem 0 0;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-muted);
  }

  dt {
    white-space: nowrap;
  }

  dd {
    margin: 0;
  }

  kbd {
    display: inline-block;
    padding: 0.05rem 0.35rem;
    border: 1px solid var(--border);
    border-bottom-width: 2px;
    border-radius: 4px;
    background: var(--bg-panel);
    font-family: var(--font-ui);
    font-size: 0.8rem;
  }

  .or {
    margin: 0 0.3rem;
    color: var(--fg-muted);
    font-size: 0.75rem;
  }
</style>
