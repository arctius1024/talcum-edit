<script lang="ts">
  import { SCENE_STATUSES, type Scene, type SceneMeta, type SearchMatch } from "./api.ts";
  import Backlinks from "./Backlinks.svelte";
  import type { Backlink } from "./links.ts";

  let {
    scene,
    chapterTitle,
    words,
    povs,
    tags,
    backlinks,
    onOpenLink,
    onUpdate,
    onClose,
  }: {
    scene: Scene;
    chapterTitle: string;
    words: number;
    /** POVs used anywhere in the project, for suggestions. */
    povs: string[];
    /** Tags used anywhere in the project, for suggestions. */
    tags: string[];
    /** Links to this scene. */
    backlinks: Backlink[];
    onOpenLink: (file: string, match: SearchMatch) => void;
    onUpdate: (patch: Partial<SceneMeta>) => void;
    onClose: () => void;
  } = $props();

  let tagDraft = $state("");

  const tagSuggestions = $derived(tags.filter((t) => !hasTag(t)));

  function hasTag(tag: string) {
    const lower = tag.toLowerCase();
    return scene.tags.some((t) => t.toLowerCase() === lower);
  }

  /** Adds comma-separated tags from the draft, skipping blanks and duplicates. */
  function commitTags() {
    const added: string[] = [];
    for (const raw of tagDraft.split(",")) {
      const tag = raw.trim().replace(/\s+/g, " ");
      const lower = tag.toLowerCase();
      if (tag && !hasTag(tag) && !added.some((t) => t.toLowerCase() === lower)) added.push(tag);
    }
    tagDraft = "";
    if (added.length) onUpdate({ tags: [...scene.tags, ...added] });
  }

  function tagKeys(e: KeyboardEvent) {
    if (e.key === "Enter" || e.key === ",") {
      e.preventDefault();
      commitTags();
    } else if (e.key === "Backspace" && tagDraft === "" && scene.tags.length) {
      onUpdate({ tags: scene.tags.slice(0, -1) });
    }
  }

  function removeTag(tag: string) {
    onUpdate({ tags: scene.tags.filter((t) => t !== tag) });
  }
</script>

<aside class="inspector">
  <header>
    <div class="heading">
      <h2>{scene.title}</h2>
      <span class="sub">{chapterTitle} · {words.toLocaleString()} words</span>
    </div>
    <button class="close" title="Close (Ctrl+Alt+I)" onclick={onClose}>✕</button>
  </header>

  <label>
    Status
    <select value={scene.status} onchange={(e) => onUpdate({ status: e.currentTarget.value as SceneMeta["status"] })}>
      {#each SCENE_STATUSES as status (status)}
        <option value={status}>{status[0].toUpperCase() + status.slice(1)}</option>
      {/each}
    </select>
  </label>

  <label>
    POV
    <input
      value={scene.pov}
      list="pov-suggestions"
      placeholder="Point-of-view character"
      oninput={(e) => onUpdate({ pov: e.currentTarget.value })}
      onchange={(e) => onUpdate({ pov: e.currentTarget.value.trim() })}
    />
    <datalist id="pov-suggestions">
      {#each povs as pov (pov)}<option value={pov}></option>{/each}
    </datalist>
  </label>

  <div class="field">
    <label for="tag-input">Tags</label>
    <div class="tags">
      {#each scene.tags as tag (tag)}
        <span class="tag">
          {tag}
          <button title="Remove tag" aria-label={`Remove tag ${tag}`} onclick={() => removeTag(tag)}>✕</button>
        </span>
      {/each}
      <input
        id="tag-input"
        bind:value={tagDraft}
        list="tag-suggestions"
        placeholder={scene.tags.length ? "" : "Add tags…"}
        onkeydown={tagKeys}
        onblur={commitTags}
      />
      <datalist id="tag-suggestions">
        {#each tagSuggestions as tag (tag)}<option value={tag}></option>{/each}
      </datalist>
    </div>
  </div>

  <label class="grow">
    Synopsis
    <textarea
      value={scene.synopsis}
      placeholder="What happens in this scene?"
      oninput={(e) => onUpdate({ synopsis: e.currentTarget.value })}
    ></textarea>
  </label>

  <Backlinks links={backlinks} onOpen={onOpenLink} />
</aside>

<style>
  .inspector {
    height: 100%;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    padding: 1rem 0.9rem;
    background: var(--bg-panel);
    border-left: 1px solid var(--border);
    font-size: 0.8rem;
  }

  header {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
  }

  .heading {
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    color: var(--fg-muted);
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

  label,
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    color: var(--fg-muted);
  }

  .grow {
    flex: 1;
    min-height: 8rem;
  }

  input,
  select,
  textarea,
  .tags {
    color: var(--fg);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.3rem 0.4rem;
  }

  input:focus,
  select:focus,
  textarea:focus,
  .tags:focus-within {
    outline: none;
    border-color: var(--accent);
  }

  select {
    font: inherit;
  }

  textarea {
    flex: 1;
    resize: none;
    font-family: var(--font-prose);
    font-size: 0.95rem;
    line-height: 1.5;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    align-items: center;
  }

  .tags input {
    flex: 1;
    min-width: 5rem;
    border: none;
    padding: 0.1rem;
    background: transparent;
  }

  .tag {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
    padding: 0.05rem 0.2rem 0.05rem 0.45rem;
    border-radius: 999px;
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }

  .tag button {
    font-size: 0.6rem;
    color: var(--fg-muted);
    padding: 0.1rem 0.2rem;
  }

  .tag button:hover {
    color: var(--fg);
  }
</style>
