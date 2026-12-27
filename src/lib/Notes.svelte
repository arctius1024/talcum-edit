<script module lang="ts">
  export interface SaveState {
    status: "saved" | "pending" | "saving" | "error";
    error: string;
  }

  /**
   * Unsaved text by project and file. Kept outside the component so text that
   * could not be saved is retried even after the notes were unmounted.
   */
  const unsaved = new Map<string, { root: string; file: string; text: string }>();
  const keyOf = (root: string, file: string) => `${root}\n${file}`;
</script>

<script lang="ts">
  import { modKey, shortcutText } from "./platform.ts";
  import { onMount, tick } from "svelte";
  import { ask, message } from "@tauri-apps/plugin-dialog";
  import * as api from "./api.ts";
  import Backlinks from "./Backlinks.svelte";
  import Editor from "./Editor.svelte";
  import type { FocusUnit } from "./focusMode.ts";
  import { backlinksTo, type LinkTarget } from "./links.ts";
  import { countWords } from "./wordcount.ts";

  let {
    root,
    visible,
    typewriter,
    focusUnit,
    preview,
    list,
    targets,
    links,
    onRefresh,
    onRename,
    onOpenLink,
    onOpenAt,
    onSelect,
    onOpened,
    onEdited,
    onRenamed,
    onGone,
    onSaveState,
    onNotify,
    onClose,
  }: {
    root: string;
    /** Hidden notes stay mounted, keeping the open note and its undo history. */
    visible: boolean;
    typewriter: boolean;
    focusUnit: FocusUnit | null;
    preview: boolean;
    list: api.Notes;
    /** What links can point to. */
    targets: LinkTarget[];
    /** All links in the project. */
    links: api.SceneMatches[];
    /** Reloads `list`. */
    onRefresh: () => Promise<void>;
    /** Runs a rename, which returns the old and new file, and updates the links to the note. */
    onRename: (rename: () => Promise<Record<string, string>>) => Promise<void>;
    onOpenLink: (target: string) => void;
    /** Opens a scene or note at a match. */
    onOpenAt: (file: string, match: api.SearchMatch) => void;
    /** A note was chosen in the list, to open in a tab of its own if `keep`. */
    onSelect: (file: string, keep: boolean) => void;
    /** A note is now the open one. */
    onOpened: (file: string) => void;
    /** The open note is being written, not just looked at. */
    onEdited: (file: string) => void;
    /** Called before the list has the new name. */
    onRenamed: (from: string, to: string) => void;
    /** The open note was deleted, or moved by another program. */
    onGone: (file: string) => void;
    onSaveState: (state: SaveState) => void;
    /** Shows a transient message. */
    onNotify: (text: string) => void;
    onClose: () => void;
  } = $props();

  const SAVE_DELAY_MS = 800;

  let listError = $state("");
  /** The open note. */
  let note = $state<api.Note | null>(null);
  let titleDraft = $state("");
  let words = $state(0);
  /** The open note's file is being moved; typing waits, or it would be saved under the old name. */
  let busy = $state(false);
  let host: HTMLElement;
  let titleInput = $state<HTMLInputElement>();
  let editor: ReturnType<typeof Editor>;

  /** Folders with their notes; notes outside any folder come last, if there are any. */
  const groups = $derived(
    [...list.folders, ""]
      .map((folder) => ({ folder, notes: list.notes.filter((n) => n.folder === folder) }))
      .filter((g) => g.folder || g.notes.length),
  );

  const backlinks = $derived(note ? backlinksTo(links, targets, note.file) : []);

  async function refreshList() {
    try {
      await onRefresh();
      listError = "";
    } catch (e) {
      listError = String(e);
    }
  }

  // ---- Saving -------------------------------------------------------------------

  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let saving: Promise<void> = Promise.resolve();

  function onEdit(text: string) {
    if (!note) return;
    words = countWords(text);
    unsaved.set(keyOf(root, note.file), { root, file: note.file, text });
    onEdited(note.file);
    onSaveState({ status: "pending", error: "" });
    clearTimeout(saveTimer);
    saveTimer = setTimeout(flush, SAVE_DELAY_MS);
  }

  /** Saves everything typed so far; saves run one at a time. */
  export function flush(): Promise<void> {
    clearTimeout(saveTimer);
    saving = saving.then(saveAll);
    return saving;
  }

  async function saveAll() {
    if (!unsaved.size) return;
    onSaveState({ status: "saving", error: "" });
    let error = "";
    for (const [key, p] of [...unsaved]) {
      unsaved.delete(key);
      try {
        await api.writeScene(p.root, p.file, p.text);
      } catch (e) {
        try {
          if (!api.isConflict(e)) throw e;
          await resolveConflict(p);
        } catch (e) {
          if (!unsaved.has(key)) unsaved.set(key, p);
          error = String(e);
        }
      }
    }
    onSaveState(error ? { status: "error", error } : { status: unsaved.size ? "pending" : "saved", error: "" });
  }

  /** As for scenes: the user picks a version, and the other one goes to the trash. */
  async function resolveConflict(p: { root: string; file: string; text: string }) {
    const title = p.file.slice(p.file.lastIndexOf("/") + 1, -".md".length);
    const keepMine = await ask(
      `The note “${title}” was changed outside Talcum while you had unsaved edits.\n\n` +
        "Keep your version, or load the one on disk? The other version is kept in the project's trash.",
      { title: "Note changed on disk", kind: "warning", okLabel: "Keep mine", cancelLabel: "Load from disk" },
    );
    // Typing may have continued meanwhile; the newest text is "mine".
    const key = keyOf(p.root, p.file);
    const mine = unsaved.get(key)?.text ?? p.text;
    unsaved.delete(key);
    try {
      const disk = await api.readScene(p.root, p.file);
      const stashAs = (label: string) => p.file.replace(/\.md$/, ` (${label}).md`);
      if (keepMine) {
        await api.stashNote(p.root, stashAs("disk version"), disk);
        await api.writeScene(p.root, p.file, mine, true);
      } else {
        await api.stashNote(p.root, stashAs("your version"), mine);
        if (p.root === root) editor.replace(p.file, disk);
        if (p.root === root && note?.file === p.file) words = countWords(disk);
      }
    } catch (e) {
      if (!unsaved.has(key)) unsaved.set(key, { ...p, text: mine });
      throw e;
    }
  }

  // ---- Opening --------------------------------------------------------------------

  /** Numbers openings, so a slow one can't override a newer one. */
  let opening = 0;
  /** The rename or deletion under way, if any. */
  let changing: Promise<void> = Promise.resolve();

  async function open(target: api.Note) {
    const current = ++opening;
    // Clicking a note while the title has the focus also commits the title.
    await changing;
    if (current !== opening || !list.notes.some((n) => n.file === target.file)) return;
    if (target.file === note?.file) {
      editor.focus();
      return;
    }
    await flush();
    try {
      const disk = await api.readScene(root, target.file);
      if (current !== opening) return;
      // Text that could not be saved comes first. No awaits until `note` and the
      // editor agree, or an edit could be saved to the wrong file.
      const text = unsaved.get(keyOf(root, target.file))?.text ?? disk;
      editor.load(target.file, text, false);
      showDiskText(target.file, text); // the editor may have cached an older version
      note = target;
      titleDraft = target.title;
      words = countWords(text);
      onOpened(target.file);
      await tick(); // the editor can't take focus while no note is open
      if (visible) editor.focus();
    } catch (e) {
      await message(String(e), { title: "Could not open the note", kind: "error" });
      await refreshList();
    }
  }

  /** Puts a version from disk in the open note's editor if it differs from what is shown. */
  function showDiskText(file: string, text: string) {
    if (unsaved.has(keyOf(root, file)) || text.replace(/\r\n?/g, "\n") === editor.text()) return false;
    editor.replace(file, text);
    words = countWords(text);
    return true;
  }

  /** Opens the note at a project path, with `match` selected if given. */
  export async function show(file: string, match?: api.SearchMatch) {
    await refreshList();
    const target = list.notes.find((n) => n.file === file);
    if (!target) return;
    await open(target);
    if (match && note?.file === file) editor.reveal(match.line, match.column, match.length);
  }

  /** Shows a note again after its file was rewritten by Talcum. */
  export async function reload(file: string) {
    if (note?.file !== file) return; // read again when it is opened
    const text = await api.readScene(root, file);
    if (note?.file === file) showDiskText(file, text);
  }

  export function focus() {
    if (note) editor.focus();
    else host.focus();
  }

  /** Re-measures layout, e.g. after the font or text size changes. */
  export function refresh() {
    editor?.refresh();
  }

  /** Leaves no note open. The editor keeps its undo history for when it is opened again. */
  export function close() {
    opening++;
    note = null;
    host.focus();
  }

  function closeDeleted({ file }: api.Note) {
    close();
    editor.forget(file);
    onGone(file);
  }

  // ---- Creating, renaming, deleting --------------------------------------------------

  async function create(folder: string) {
    try {
      const created = await api.newNote(root, folder);
      await refreshList();
      await open(created);
      onEdited(created.file);
      titleInput?.focus();
      titleInput?.select();
    } catch (e) {
      await message(String(e), { title: "Could not create a note", kind: "error" });
    }
  }

  function withFile(title: string, change: (open: api.Note) => Promise<void>) {
    if (!busy) changing = changeFile(title, change);
    return changing;
  }

  /** Runs `change` on the open note's file with typing held back and its text saved. */
  async function changeFile(title: string, change: (open: api.Note) => Promise<void>) {
    if (!note) return;
    const target = $state.snapshot(note);
    busy = true;
    try {
      await tick();
      await flush();
      if (unsaved.has(keyOf(root, target.file))) throw new Error("The note's latest changes could not be saved.");
      if (note?.file === target.file) await change(target);
    } catch (e) {
      titleDraft = note?.title ?? "";
      await message(e instanceof Error ? e.message : String(e), { title, kind: "error" });
    } finally {
      busy = false;
    }
    await refreshList();
  }

  async function rename(folder: string, title: string) {
    if (!note || (folder === note.folder && title.trim() === note.title)) {
      titleDraft = note?.title ?? "";
      return;
    }
    await withFile("Could not rename the note", async (old) => {
      await onRename(async () => {
        const renamed = await api.renameNote(root, old.file, folder, title);
        editor.rekey(old.file, renamed.file);
        onRenamed(old.file, renamed.file);
        note = renamed;
        titleDraft = renamed.title;
        await refreshList();
        return { [old.file]: renamed.file };
      });
    });
  }

  function titleKeys(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      // Blurring commits the title; the editor accepts focus once that is done.
      rename(note?.folder ?? "", titleDraft).then(async () => {
        await tick();
        editor.focus();
      });
    } else if (e.key === "Escape") {
      titleDraft = note?.title ?? "";
      editor.focus();
    }
  }

  async function remove() {
    if (!note) return;
    if (!(await ask(`Move the note “${note.title}” to the project trash?`, { kind: "warning" }))) return;
    await withFile("Could not delete the note", async (old) => {
      await api.trashNote(root, old.file);
      closeDeleted(old);
    });
  }

  // ---- Changes outside Talcum ----------------------------------------------------------

  const changeTimers = new Map<string, ReturnType<typeof setTimeout>>();

  /** One external save emits several events; act on the last per file. */
  function onChanged(change: api.SceneChanged) {
    if (change.root !== root || !change.file.startsWith("notes/")) return;
    clearTimeout(changeTimers.get(change.file));
    changeTimers.set(
      change.file,
      setTimeout(() => {
        changeTimers.delete(change.file);
        handleChange(change);
      }, 300),
    );
  }

  async function handleChange({ file, words: onDisk }: api.SceneChanged) {
    await refreshList();
    if (note?.file !== file) return; // read again when it is opened
    if (unsaved.has(keyOf(root, file))) {
      await flush(); // recreates a deleted file; a changed one asks which version to keep
      return;
    }
    const gone = note;
    const { title } = gone;
    if (onDisk === null) {
      // Deleted, or renamed by another program: it is in the list under its new name.
      closeDeleted(gone);
      onNotify(`The note “${title}” was moved or deleted outside Talcum.`);
      return;
    }
    try {
      const text = await api.readScene(root, file);
      if (note?.file === file && showDiskText(file, text)) {
        onNotify(`Reloaded the note “${title}”: it was changed outside Talcum.`);
      }
    } catch (e) {
      onNotify(`Could not reload the note “${title}”: ${e}`);
    }
  }

  onMount(() => {
    refreshList();
    flush(); // anything an earlier instance could not save
    const unlisten = api.onSceneChanged(onChanged);
    return () => {
      clearTimeout(saveTimer);
      for (const timer of changeTimers.values()) clearTimeout(timer);
      unlisten.then((f) => f());
    };
  });

  // On being shown, take the focus from the scene editor underneath.
  $effect(() => {
    if (!visible) return;
    refreshList();
    tick().then(focus);
  });
</script>

<!-- Folders renamed elsewhere cause no file events, so the list is also reloaded on returning to the window. -->
<svelte:window onfocus={() => visible && refreshList()} />

<section class={["notes", { hidden: !visible }]} inert={!visible} aria-label="Notes" tabindex="-1" bind:this={host}>
  <nav aria-label="Notes list">
    <header>
      <h1>Notes</h1>
      <button class="quiet" title={shortcutText("Back to the manuscript (Ctrl+Alt+N)")} aria-label="Back to the manuscript" onclick={onClose}>
        ✕
      </button>
    </header>
    {#if listError}<p class="error">{listError}</p>{/if}
    {#each groups as group (group.folder)}
      <div class="group">
        <div class="group-head">
          <h2>{group.folder || "Other"}</h2>
          <button
            class="quiet"
            title={`New note in ${group.folder || "notes"}`}
            aria-label={`New note in ${group.folder || "notes"}`}
            onclick={() => create(group.folder)}
          >
            ＋
          </button>
        </div>
        <ul>
          {#each group.notes as item (item.file)}
            <li>
              <button
                class={["item", { active: item.file === note?.file }]}
                aria-current={item.file === note?.file}
                onclick={(e) => onSelect(item.file, modKey(e))}
                onmousedown={(e) => e.button === 1 && e.preventDefault()}
                onauxclick={(e) => e.button === 1 && onSelect(item.file, true)}
              >
                {item.title}
              </button>
            </li>
          {/each}
        </ul>
      </div>
    {/each}
  </nav>

  <div class="pane">
    {#if note}
      <div class="note-head">
        <input
          class="title"
          aria-label="Title"
          bind:this={titleInput}
          bind:value={titleDraft}
          onkeydown={titleKeys}
          onblur={() => rename(note?.folder ?? "", titleDraft)}
        />
        <span class="words">{words.toLocaleString()} words</span>
        <select
          aria-label="Folder"
          value={note.folder}
          disabled={busy}
          onchange={(e) => rename(e.currentTarget.value, note?.title ?? "")}
        >
          {#each list.folders as folder (folder)}<option value={folder}>{folder}</option>{/each}
          <option value="">Other</option>
        </select>
        <button class="quiet" title="Move to the trash" onclick={remove}>Delete</button>
      </div>
    {:else}
      <p class="none">Choose a note, or add one with ＋.</p>
    {/if}
    <div class={["editor-host", { hidden: !note }]} inert={!note || busy}>
      <Editor bind:this={editor} onChange={onEdit} {typewriter} {focusUnit} {preview} links={targets} {onOpenLink} />
    </div>
    {#if backlinks.length}
      <div class="linked"><Backlinks links={backlinks} onOpen={onOpenAt} /></div>
    {/if}
  </div>
</section>

<style>
  .notes {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-columns: 260px 1fr;
    background: var(--bg);
    outline: none;
  }

  /* CodeMirror sets no visibility of its own, so this hides it too. */
  .hidden {
    visibility: hidden;
  }

  nav {
    min-height: 0;
    overflow-y: auto;
    padding: 1rem 0.5rem;
    background: var(--bg-panel);
    border-right: 1px solid var(--border);
    user-select: none;
  }

  nav header,
  .group-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 0.5rem;
  }

  nav header {
    padding-bottom: 0.75rem;
  }

  h1 {
    margin: 0;
    font-size: 1.05rem;
    font-weight: 600;
  }

  h2 {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-muted);
  }

  .group {
    margin-bottom: 0.75rem;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .item {
    width: 100%;
    padding: 0.35rem 0.5rem 0.35rem 1.1rem;
    border-radius: 4px;
    overflow: hidden;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .item:hover {
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .item.active {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }

  .quiet {
    padding: 0.2rem 0.45rem;
    border-radius: 3px;
    color: var(--fg-muted);
  }

  .quiet:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 8%, transparent);
  }

  .pane {
    position: relative;
    display: flex;
    flex-direction: column;
    padding-top: var(--tabs-height); /* the page puts the tabs there */
    min-width: 0;
    min-height: 0;
  }

  .note-head {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--border);
    font-size: 0.8rem;
  }

  .title {
    flex: 1;
    min-width: 0;
    padding: 0.2rem 0.4rem;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    font-size: 1.05rem;
    font-weight: 600;
  }

  .title:hover {
    border-color: var(--border);
  }

  .title:focus {
    outline: none;
    border-color: var(--accent);
  }

  .words {
    flex: none;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }

  select {
    max-width: 12rem;
    padding: 0.2rem 0.3rem;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--bg);
    color: var(--fg);
    font: inherit;
  }

  .editor-host {
    flex: 1;
    min-height: 0;
  }

  .linked {
    flex: none;
    max-height: 30%;
    overflow-y: auto;
    padding: 0.6rem 1rem;
    border-top: 1px solid var(--border);
    background: var(--bg-panel);
  }

  .none {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    margin: 0;
    color: var(--fg-muted);
  }

  .error {
    padding: 0 0.5rem;
    font-size: 0.8rem;
    color: #c0392b;
  }
</style>
