<script lang="ts">
  import type { SearchMatch } from "./api.ts";
  import type { Backlink } from "./links.ts";

  let {
    links,
    onOpen,
  }: {
    links: Backlink[];
    /** Opens the scene or note `file` at the link. */
    onOpen: (file: string, match: SearchMatch) => void;
  } = $props();
</script>

{#if links.length}
  <section class="backlinks" aria-label="Linked from">
    <h3>Linked from</h3>
    <ul>
      {#each links as { source, match } (`${source.file}:${match.line}:${match.column}`)}
        <li>
          <button onclick={() => onOpen(source.file, match)}>
            <span class="source">{source.group ? `${source.group} › ` : ""}{source.title}</span>
            <span class="context">{match.before}<b>{match.text}</b>{match.after}</span>
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .backlinks {
    font-size: 0.8rem;
  }

  h3 {
    margin: 0 0 0.3rem;
    font-size: inherit;
    font-weight: 400;
    color: var(--fg-muted);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  button {
    display: grid;
    width: 100%;
    gap: 0.1rem;
    padding: 0.3rem 0.4rem;
    border-radius: 4px;
    text-align: left;
  }

  button:hover {
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .context {
    font-family: var(--font-prose);
    color: var(--fg-muted);
  }

  b {
    font-weight: 400;
    color: var(--accent);
  }
</style>
