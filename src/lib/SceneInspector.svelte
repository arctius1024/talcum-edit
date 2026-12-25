<script lang="ts">
  import { SCENE_STATUSES, type Scene, type SceneMeta, type SearchMatch } from "./api.ts";
  import Backlinks from "./Backlinks.svelte";
  import { isNoteIn, resolveLink, type Backlink, type LinkTarget } from "./links.ts";

  let {
    scene,
    chapterTitle,
    words,
    povs,
    tags,
    targets,
    linked,
    backlinks,
    onOpenLink,
    onOpenNote,
    onUpdate,
  }: {
    scene: Scene;
    chapterTitle: string;
    words: number;
    /** POVs used anywhere in the project, for suggestions. */
    povs: string[];
    /** Tags used anywhere in the project, for suggestions. */
    tags: string[];
    /** What links can point to. */
    targets: LinkTarget[];
    /** The notes this scene links to. */
    linked: LinkTarget[];
    /** Links to this scene. */
    backlinks: Backlink[];
    onOpenLink: (file: string, match: SearchMatch) => void;
    onOpenNote: (file: string) => void;
    onUpdate: (patch: Partial<SceneMeta>) => void;
  } = $props();

  let tagDraft = $state("");

  /** The character note named by the scene's POV, if there is one. */
  const povNote = $derived(
    resolveLink(
      targets.filter((t) => isNoteIn(t, "Characters")),
      scene.pov,
    ),
  );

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

{#snippet notesIn(folder: string, notes: LinkTarget[])}
  <section aria-label={folder}>
    <h3>{folder}</h3>
    {#if notes.length}
      <ul>
        {#each notes as note (note.file)}
          <li>
            <button class="note" title="Open the note" onclick={() => onOpenNote(note.file)}>
              <span class="name">{note.title}</span>
              {#if note.file === povNote?.file}<span class="role">POV</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="none">None linked in the text with [[ ]]</p>
    {/if}
  </section>
{/snippet}

<div class="inspector">
  <section>
    <h2 title={scene.title}>{scene.title}</h2>
    <p class="sub">{chapterTitle} · {words.toLocaleString()} words</p>
    <span class={["status", scene.status]}>
      <select
        aria-label="Status"
        value={scene.status}
        onchange={(e) => onUpdate({ status: e.currentTarget.value as SceneMeta["status"] })}
      >
        {#each SCENE_STATUSES as status (status)}
          <option value={status}>{status[0].toUpperCase() + status.slice(1)}</option>
        {/each}
      </select>
    </span>
  </section>

  <section>
    <h3><label for="synopsis-input">Synopsis</label></h3>
    <textarea
      id="synopsis-input"
      value={scene.synopsis}
      placeholder="What happens in this scene?"
      oninput={(e) => onUpdate({ synopsis: e.currentTarget.value })}
    ></textarea>
  </section>

  <section>
    <h3>
      <label for="pov-input">Point of view</label>
      {#if povNote}
        <button class="open" onclick={() => povNote && onOpenNote(povNote.file)}>Open note</button>
      {/if}
    </h3>
    <input
      id="pov-input"
      value={scene.pov}
      list="pov-suggestions"
      placeholder="Point-of-view character"
      oninput={(e) => onUpdate({ pov: e.currentTarget.value })}
      onchange={(e) => onUpdate({ pov: e.currentTarget.value.trim() })}
    />
    <datalist id="pov-suggestions">
      {#each povs as pov (pov)}<option value={pov}></option>{/each}
    </datalist>
  </section>

  <section>
    <h3><label for="tag-input">Tags</label></h3>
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
  </section>

  {@render notesIn("Characters", linked.filter((t) => isNoteIn(t, "Characters")))}
  {@render notesIn("Places", linked.filter((t) => isNoteIn(t, "Places")))}
  <Backlinks links={backlinks} onOpen={onOpenLink} />
</div>

<style>
  .inspector {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    font-size: 0.8rem;
  }

  /* Reaches into Backlinks, which is the last section. */
  .inspector > :global(section) {
    padding: 0.8rem 0.9rem;
  }

  .inspector > :global(section + section) {
    border-top: 1px solid var(--border);
  }

  .inspector :global(h3) {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    margin: 0 0 0.4rem;
    font-size: inherit;
    font-weight: 600;
    color: var(--fg);
  }

  h2 {
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  p {
    margin: 0;
  }

  .sub,
  .none {
    color: var(--fg-muted);
  }

  .status {
    --color: var(--fg-muted);
    position: relative;
    display: inline-block;
    margin-top: 0.6rem;
    border-radius: 999px;
    background: color-mix(in srgb, var(--color) 18%, transparent);
  }

  .status.revised {
    --color: var(--status-revised);
  }

  .status.final {
    --color: var(--status-final);
  }

  .status:hover {
    background: color-mix(in srgb, var(--color) 28%, transparent);
  }

  .status:focus-within {
    outline: 1.5px solid var(--accent);
  }

  /* The dot from the binder; hollow for drafts. */
  .status::before {
    content: "";
    position: absolute;
    left: 0.6rem;
    top: calc(50% - 0.25rem);
    width: 0.5rem;
    height: 0.5rem;
    border: 1.5px solid var(--color);
    border-radius: 50%;
    pointer-events: none;
  }

  .status:not(.draft)::before {
    background: var(--color);
  }

  .status select {
    appearance: none;
    padding: 0.2rem 0.7rem 0.2rem 1.45rem;
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    outline: none;
    cursor: pointer;
  }

  .status option {
    color: var(--fg);
    background: var(--bg);
  }

  input,
  textarea,
  .tags {
    width: 100%;
    color: var(--fg);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.3rem 0.4rem;
  }

  input:focus,
  textarea:focus,
  .tags:focus-within {
    outline: none;
    border-color: var(--accent);
  }

  textarea {
    display: block;
    height: 8rem;
    min-height: 4rem;
    resize: vertical;
    font-family: var(--font-prose);
    font-size: 0.95rem;
    line-height: 1.5;
  }

  .open {
    padding: 0;
    font-weight: 400;
    color: var(--accent);
  }

  .open:hover {
    text-decoration: underline;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    align-items: center;
  }

  .tags input {
    flex: 1;
    width: auto;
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

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .note {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    width: 100%;
    padding: 0.3rem 0.4rem;
    border-radius: 4px;
    text-align: left;
  }

  .note:hover {
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .role {
    font-size: 0.7rem;
    color: var(--fg-muted);
  }
</style>
