<script lang="ts">
  import { onMount, tick } from "svelte";
  import { dirname, join } from "@tauri-apps/api/path";
  import { shortcutText } from "#lib/platform.ts";
  import { ask, message, open, save } from "@tauri-apps/plugin-dialog";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import AiDialog from "#lib/AiDialog.svelte";
  import Binder from "#lib/Binder.svelte";
  import Editor from "#lib/Editor.svelte";
  import GoalPopover, { type Goals } from "#lib/GoalPopover.svelte";
  import Notes from "#lib/Notes.svelte";
  import Planner, { type PlanView } from "#lib/Planner.svelte";
  import Rail, { type RailView } from "#lib/Rail.svelte";
  import ReviewPanel, { type RunningReview } from "#lib/ReviewPanel.svelte";
  import SceneHeading from "#lib/SceneHeading.svelte";
  import SceneInspector from "#lib/SceneInspector.svelte";
  import SearchPanel, { type SearchState } from "#lib/SearchPanel.svelte";
  import SettingsDialog from "#lib/SettingsDialog.svelte";
  import ExportDialog from "#lib/ExportDialog.svelte";
  import ImportDialog from "#lib/ImportDialog.svelte";
  import ShortcutsDialog from "#lib/ShortcutsDialog.svelte";
  import SnapshotDialog from "#lib/SnapshotDialog.svelte";
  import BackupDialog from "#lib/BackupDialog.svelte";
  import Statistics from "#lib/Statistics.svelte";
  import Tabs, { type TabView } from "#lib/Tabs.svelte";
  import TrashDialog from "#lib/TrashDialog.svelte";
  import type { EditInfo } from "#lib/Editor.svelte";
  import Menu, { type MenuItem } from "#lib/Menu.svelte";
  import {
    BOOK,
    SKETCHES,
    SKETCHES_AT,
    groupAt,
    loadFolded,
    renumbered,
    saveFolded,
    sketchTitle,
  } from "#lib/binder.ts";
  import { backupName, backupTime } from "#lib/backups.ts";
  import { EXPORT_FORMATS, exportName } from "#lib/export.ts";
  import { dismissalOf, quoteFinder, sameDismissal } from "#lib/reviews.ts";
  import { saveQueue, type SaveState } from "#lib/saves.ts";
  import { formatTime, isLargeDeletion } from "#lib/snapshots.ts";
  import { isNote, keepTab, loadTabs, moveTab, neighbour, openTab, saveTabs, type Tab } from "#lib/tabs.ts";
  import { keysOf, matchShortcut, type ShortcutId } from "#lib/shortcuts.ts";
  import { applySettings, normalize, onSystemThemeChange } from "#lib/settings.ts";
  import type { FocusUnit } from "#lib/focusMode.ts";
  import { backlinksTo, linkedNotes, relink, resolveLink, type LinkTarget } from "#lib/links.ts";
  import * as api from "#lib/api.ts";
  import type { Manifest } from "#lib/api.ts";
  import { countWords } from "#lib/wordcount.ts";
  import { localDate, streak, sumLastDays } from "#lib/history.ts";

  const LAST_PROJECT_KEY = "talcum.lastProject";
  const SAVE_DELAY_MS = 800;
  type OverlayView = Exclude<RailView, "manuscript">;
  /** Longest the window waits for the closing backup, e.g. on a stalled network drive. */
  const CLOSE_BACKUP_MS = 15_000;

  let root = $state<string | null>(null);
  let manifest = $state<Manifest | null>(null);
  let counts = $state<Record<string, number>>({});
  let activeId = $state<string | null>(null);
  /** The note open in the notes view, if any; that view may be hidden. */
  let openNote = $state<string | null>(null);
  let tabs = $state.raw<Tab[]>([]);
  /** Of the text of scenes and notes. */
  let textSave = $state.raw<SaveState>({ status: "saved", error: "" });
  /** Net words typed since the project was opened. */
  let sessionWords = $state(0);
  let history = $state<Record<string, api.DayStats>>({});
  let historyError = $state("");
  let today = $state(localDate());
  /** The binder and the rail beside it. */
  let showBinder = $state(true);
  /** Folded parts of the binder tree; see `binder.ts`. */
  let folded = $state.raw<string[]>([]);
  let typewriter = $state(false);
  let focusMode = $state(false);
  let showGoals = $state(false);
  /** The panel right of the editor, and which of its tabs is open. */
  let showInspector = $state(false);
  let sideTab = $state<"details" | "review">("details");
  let showAiSettings = $state(false);
  let aiConfig = $state.raw<api.AiConfig | null>(null);
  /** The project's AI reviews; null if they couldn't be read, so they are never overwritten. */
  let reviews = $state.raw<api.Reviews | null>(null);
  let reviewsError = $state("");
  let running = $state<RunningReview | null>(null);
  /** Why the last review failed, shown with the scene it was of. */
  let reviewFailure = $state<{ file: string; error: string } | null>(null);
  let showSettings = $state(false);
  let showShortcuts = $state(false);
  let showTrash = $state(false);
  let showBackups = $state(false);
  let showSearch = $state(false);
  /** What is shown over the scene editor, or null while writing. */
  let plan = $state<OverlayView | null>(null);
  /** Neither the open scene nor its card is on screen, so what concerns the scene is hidden too. */
  const sceneHidden = $derived(plan === "notes" || plan === "statistics");
  /** Set once notes are opened: they stay mounted, keeping the open note and its undo history. */
  let notesMounted = $state(false);
  let notes = $state<ReturnType<typeof Notes>>();
  let noteList = $state<api.Notes>({ folders: [], notes: [] });
  /** Every `[[link]]` in the project; only kept up to date while notes or scene details are on screen. */
  let links = $state.raw<api.SceneMatches[]>([]);
  /** Of the manifest: titles, order, scene details and settings. */
  let manifestSave = $state<SaveState>({ status: "saved", error: "" });
  /** When something was last saved, in unix ms. */
  let savedAt = $state<number | null>(null);
  let search = $state<SearchState>({ text: "", replacement: "", matchCase: false, wholeWord: false });
  let searchPanel = $state<ReturnType<typeof SearchPanel>>();
  /** Bumped when scenes or the manifest change on disk, so an open search runs again. */
  let contentRevision = $state(0);
  /** A project-wide replace or its undo is running; the editor is locked meanwhile. */
  let replacing = $state(false);
  /**
   * How many operations are replacing the open project: loading another, or restoring a backup.
   * Nothing can be changed meanwhile, as it would be lost, or saved over what was restored.
   */
  let locks = $state(0);
  let restoring = false;
  /** The last project-wide replace, for undoing it. */
  let lastReplace = $state<{
    query: api.SearchQuery;
    replacement: string;
    scenes: { file: string; snapshot: string }[];
  } | null>(null);
  let backupsRunning = $state(0);
  let backupError = $state("");
  /** Outcome of the last successful backup or check, shown in the dialog. */
  let backupStatus = $state("");
  /** Bumped when a backup finishes, so the dialog reloads its list. */
  let backupRevision = $state(0);
  /** The open scene's text when the snapshots dialog opened or last restored; null when closed. */
  let snapshotText = $state<string | null>(null);
  /** Bumped when a snapshot is taken outside the dialog, so it reloads its list. */
  let snapshotRevision = $state(0);
  let showExport = $state(false);
  let exporting = $state(false);
  let exportResult = $state<api.ExportResult | null>(null);
  let exportError = $state("");
  /** Where each format was last exported to since the project was opened, to suggest it again. */
  let exportPaths: Record<string, string> = {};
  /** A markdown file or folder being imported, with its preview. */
  let importing = $state<{ source: string; preview: api.ImportPreview } | null>(null);
  let importBusy = $state(false);
  let spell = $state<api.SpellLanguages | null>(null);
  /** The open project's custom spellcheck dictionary. */
  let dictionary = $state<string[]>([]);
  let editor = $state<ReturnType<typeof Editor>>();

  /** The book's words; sketches aren't part of it yet. */
  const total = $derived(
    (manifest?.chapters ?? []).flatMap((c) => c.scenes).reduce((sum, s) => sum + (counts[s.file] ?? 0), 0),
  );
  const todayWords = $derived(history[today]?.words ?? 0);
  /** Fraction of `goal` reached, clamped to 0..1. */
  const progress = (value: number, goal: number) => Math.min(Math.max(value, 0) / goal, 1);
  const active = $derived(findScene(activeId));
  /** The save indicator: an error anywhere shows first, then anything not saved yet. */
  const shownSave = $derived.by(() => {
    const all: SaveState[] = [textSave, manifestSave];
    const failed = all.find((s) => s.status === "error");
    if (failed) return { status: "error", label: "Not saved", hint: failed.error };
    if (all.some((s) => s.status !== "saved")) return { status: "saving", label: "Saving…", hint: "Saving your changes" };
    const backup = !manifest?.backup.folder
      ? "Backups are off."
      : backupError
        ? "The last backup failed."
        : backupStatus;
    const saved = savedAt ? `Last saved at ${formatTime(savedAt)}.` : "Everything is saved.";
    return { status: "saved", label: "Saved", hint: `${saved} ${backup}`.trim() };
  });
  /** The key of the tab whose text is on screen; null if none is, or a view covers it. */
  const front = $derived(plan === "notes" ? openNote : plan === null ? activeId : null);
  const tabViews = $derived(
    tabs.flatMap((tab): TabView[] => {
      if (isNote(tab.key)) {
        const note = noteList.notes.find((n) => n.file === tab.key);
        return note ? [{ ...tab, title: note.title, place: note.folder || "Notes", status: null }] : [];
      }
      const found = findScene(tab.key);
      return found ? [{ ...tab, title: found.scene.title, place: found.chapter.title, status: found.scene.status }] : [];
    }),
  );
  /** The chapters, then the sketches as if they were one. */
  const groups = $derived(manifest ? [...manifest.chapters, groupAt(manifest, SKETCHES_AT)] : []);
  const allScenes = $derived(groups.flatMap((c) => c.scenes));
  /** What links can point to: notes first, then scenes in manuscript order, then sketches. */
  const linkTargets = $derived<LinkTarget[]>([
    ...noteList.notes.map(({ file, folder, title }) => ({ kind: "note" as const, file, group: folder, title })),
    ...groups.flatMap((c) =>
      c.scenes.map(({ file, title }) => ({ kind: "scene" as const, file, group: c.title, title })),
    ),
  ]);
  const povs = $derived(uniqueSorted(allScenes.map((s) => s.pov)));
  const tags = $derived(uniqueSorted(allScenes.flatMap((s) => s.tags)));

  /** Distinct non-blank values, compared case-insensitively, sorted. */
  function uniqueSorted(values: string[]) {
    const seen = new Map<string, string>();
    for (const v of values) {
      const t = v.trim();
      if (t && !seen.has(t.toLowerCase())) seen.set(t.toLowerCase(), t);
    }
    return [...seen.values()].sort((a, b) => a.localeCompare(b));
  }

  /** A scene and where it is; for a sketch, `ci` is `SKETCHES_AT`. */
  function findScene(id: string | null) {
    if (!manifest || !id) return null;
    for (const [i, chapter] of groups.entries()) {
      const ci = chapter.id === SKETCHES ? SKETCHES_AT : i;
      const si = chapter.scenes.findIndex((s) => s.id === id);
      if (si >= 0) return { ci, si, chapter, scene: chapter.scenes[si] };
    }
    return null;
  }

  // ---- Autosave -----------------------------------------------------------

  const saves = saveQueue({
    keepMine(file) {
      const note = isNote(file);
      const title = note ? file.slice(file.lastIndexOf("/") + 1, -".md".length) : (sceneByFile(file)?.title ?? file);
      return ask(
        `${note ? "The note " : ""}“${title}” was changed outside Talcum while you had unsaved edits.\n\n` +
          "Keep your version, or load the one on disk? The other version is kept in the project's trash.",
        {
          title: `${note ? "Note" : "Scene"} changed on disk`,
          kind: "warning",
          okLabel: "Keep mine",
          cancelLabel: "Load from disk",
        },
      );
    },
    async onLoad({ root: projectRoot, file, text }, mine) {
      if (!isNote(file)) await autoSnapshot(projectRoot, file, mine, "external");
      if (projectRoot !== root) return;
      if (isNote(file)) notes?.showVersion(file, text);
      else showDiskVersion(file, text);
    },
    onState(state) {
      textSave = state;
      if (state.status !== "saved") return;
      contentRevision++;
      savedAt = Date.now();
    },
  });
  let saveTimer: ReturnType<typeof setTimeout> | undefined;

  function onEdit(text: string, info: EditInfo) {
    if (!root || !active) return;
    const file = active.scene.file;
    const words = countWords(text);
    const previous = counts[file] ?? 0;
    if (!sessionSnapshots.has(file)) {
      sessionSnapshots.add(file);
      autoSnapshot(root, file, info.before(), "session");
    } else if (isLargeDeletion(info.removedWords, previous)) {
      autoSnapshot(root, file, info.before(), "deletion");
    }
    const delta = words - previous;
    keep(active.scene.id);
    counts[file] = words;
    if (delta !== 0) addWords(root, delta);
    saveSoon(file, text);
  }

  /** Saves a scene or note of the open project once typing pauses. */
  function saveSoon(file: string, text: string) {
    if (!root) return;
    saves.put(root, file, text);
    clearTimeout(saveTimer);
    saveTimer = setTimeout(flush, SAVE_DELAY_MS);
  }

  async function flush() {
    clearTimeout(saveTimer);
    await saves.flush();
    await flushManifest();
    await flushHistory();
    await syncLearnedWords();
  }

  /** Saves everything, trying again what failed before; false if something still can't be saved. */
  async function saveAll() {
    if (manifestSave.status === "error") manifestDirty = true;
    do await flush();
    while (shownSave.status !== "error" && (!saves.isEmpty() || manifestDirty)); // changed meanwhile
    return shownSave.status !== "error";
  }

  /** Saves everything before the project or window closes. If that fails, the user decides whether to go on. */
  async function savedOrAbandoned() {
    if (await saveAll()) return true;
    return ask(`Some changes could not be saved, and will be lost if you go on.\n\n${shownSave.hint}`, {
      title: "Not saved",
      kind: "warning",
      okLabel: "Continue without saving",
      cancelLabel: "Go back",
    });
  }

  // ---- Snapshots --------------------------------------------------------------

  /** Scene files given a `session` snapshot since the project was opened. */
  let sessionSnapshots = new Set<string>();

  /** Takes an automatic snapshot; failures are reported but never block editing. */
  async function autoSnapshot(projectRoot: string, file: string, content: string, kind: api.SnapshotKind) {
    if (!content.trim()) return; // nothing worth keeping, e.g. a new scene
    try {
      if (await api.takeSnapshot(projectRoot, file, content, kind)) snapshotRevision++;
    } catch (e) {
      notify(`Could not take a snapshot: ${e}`);
    }
  }

  async function takeSnapshot() {
    if (sceneHidden) return;
    if (!root || !active || !editor) return;
    try {
      await api.takeSnapshot(root, active.scene.file, editor.text(), "manual");
      snapshotRevision++;
      notify(`Snapshot of “${active.scene.title}” taken.`);
    } catch (e) {
      await message(String(e), { title: "Could not take a snapshot", kind: "error" });
    }
  }

  function toggleSnapshots() {
    if (sceneHidden) return;
    snapshotText = snapshotText === null && active && editor ? editor.text() : null;
  }

  /**
   * Replaces the open scene's text with a restored version, snapshotting the
   * current text first. Restored words don't count as written.
   */
  async function restoreText(text: string) {
    if (!root || !active || !editor) return;
    const file = active.scene.file;
    const current = editor.text();
    text = text.replace(/\r\n?/g, "\n"); // as the editor stores it, so the cursor fits
    if (text === current) return;
    await api.takeSnapshot(root, file, current, "restore"); // throws: nothing is replaced
    sessionSnapshots.add(file);
    counts[file] = countWords(text);
    editor.restore(active.scene.id, text);
    snapshotText = text;
    notify(`Restored “${active.scene.title}”. Undo (${shortcutText("Ctrl+Z")}) or the snapshot list can bring the previous text back.`);
  }

  // ---- AI review -----------------------------------------------------------------

  /** The open scene's text as of the last save or load; only needed by the review panel. */
  const reviewedText = $derived.by(() => {
    void contentRevision;
    void activeId;
    return editor?.text() ?? "";
  });

  function toggleSide(tab: typeof sideTab) {
    if (sceneHidden) return;
    showInspector = !(showInspector && sideTab === tab);
    sideTab = tab;
  }

  async function storeReviews(projectRoot: string, next: api.Reviews) {
    reviews = next;
    try {
      await api.saveReviews(projectRoot, next);
    } catch (e) {
      notify(`Could not save the review: ${e}`);
    }
  }

  /** Reviews the open scene as it is now. Writing, and switching scenes, can go on meanwhile. */
  async function reviewScene(quick: boolean) {
    if (!root || !active || !editor || !aiConfig || !reviews || running) return;
    const projectRoot = root;
    const { file, title, pov, synopsis } = active.scene;
    const text = editor.text();
    const { model } = aiConfig;
    const id = await api.generateId();
    if (root !== projectRoot || running) return;
    running = { id, file, title, started: Date.now(), findings: [] };
    reviewFailure = null;
    const inText = quoteFinder(text);
    /** Marks findings that quote something the scene doesn't say. */
    const verify = (findings: api.Finding[]) =>
      findings.map((f) => ({
        ...f,
        unverified: (!!f.quote && !inText(f.quote)) || (!!f.relatedQuote && !inText(f.relatedQuote)),
      }));
    try {
      const result = await api.reviewScene(id, { text, title, pov, synopsis, quick }, (findings) => {
        if (running?.id === id) running.findings = verify(findings);
      });
      if (!result || root !== projectRoot || !reviews) return;
      const review: api.Review = { created: Date.now(), model, quick, findings: verify(result) };
      const { dismissed } = reviews;
      const n = result.filter((f) => !dismissed.some((d) => sameDismissal(d, dismissalOf(file, f)))).length;
      notify(`Reviewed “${title}”: ${n || "no"} finding${n === 1 ? "" : "s"}.`);
      await storeReviews(projectRoot, { ...reviews, scenes: { ...reviews.scenes, [file]: review } });
    } catch (e) {
      if (root !== projectRoot) return;
      reviewFailure = { file, error: String(e) };
      notify(`Could not review “${title}”.`);
    } finally {
      if (running?.id === id) running = null;
    }
  }

  function cancelReview() {
    if (running) api.cancelReview(running.id);
    running = null;
  }

  async function dismissFinding(dismissal: api.Dismissal, dismiss: boolean) {
    if (!root || !reviews) return;
    const others = reviews.dismissed.filter((d) => !sameDismissal(d, dismissal));
    await storeReviews(root, { ...reviews, dismissed: dismiss ? [...others, dismissal] : others });
  }

  /** Selects a passage the review quoted, leaving the corkboard or outline. */
  async function showQuote(quote: string) {
    if (plan) await closePlan();
    const range = editor && quoteFinder(editor.text())(quote);
    if (range) editor?.select(range.from, range.to);
    else notify("That passage has changed since the review.");
  }

  // ---- Project search -----------------------------------------------------------

  /** Opens the search panel (or focuses it), looking for the editor's selection if there is one. */
  async function openSearch() {
    if (!manifest) return;
    const selected = plan ? "" : editor?.selectedLineText();
    if (selected?.trim()) search.text = selected;
    if (!showSearch) await flush();
    showSearch = true;
    await tick();
    searchPanel?.focus();
  }

  /** Opens a scene or note with a match selected. */
  async function openMatch(file: string, match: api.SearchMatch) {
    if (isNote(file)) return showNote(file, match);
    const scene = sceneByFile(file);
    if (!scene) return;
    await openScene(scene.id);
    if (activeId === scene.id) editor?.reveal(match.line, match.column, match.length);
  }

  /**
   * Runs a change to many files, e.g. a replace, on the saved scenes and notes and shows the result.
   * Like restoring, it doesn't count towards writing history.
   */
  async function changeScenes(
    run: (root: string) => Promise<api.ReplaceResult>,
    failure = "Could not replace",
  ): Promise<api.ReplaceResult | null> {
    if (!root || replacing) return null;
    const projectRoot = root;
    replacing = true; // no typing until the new text is shown, or it would be lost
    try {
      await tick();
      await flush();
      if (!saves.isEmpty()) throw new Error("Your latest changes could not be saved, so nothing was changed.");
      const result = await run(projectRoot);
      if (root !== projectRoot) return null;
      for (const { file, words } of result.replaced) {
        if (isNote(file)) {
          await notes?.reload(file);
          continue;
        }
        counts[file] = words;
        const scene = sceneByFile(file);
        if (!scene) continue;
        if (scene.id === activeId) editor?.replace(scene.id, await api.readScene(projectRoot, file));
        else editor?.forget(scene.id);
      }
      snapshotRevision++;
      contentRevision++;
      return result;
    } catch (e) {
      await message(e instanceof Error ? e.message : String(e), { title: failure, kind: "error" });
      return null;
    } finally {
      replacing = false;
    }
  }

  const describeReplaced = ({ replaced }: api.ReplaceResult) => {
    const n = replaced.reduce((sum, r) => sum + r.count, 0);
    return `${n.toLocaleString()} match${n === 1 ? "" : "es"} in ${replaced.length} scene${replaced.length === 1 ? "" : "s"}`;
  };

  async function reportFailures({ failed }: api.ReplaceResult) {
    if (!failed.length) return;
    const lines = failed.map(([file, error]) => `${sceneByFile(file)?.title ?? file}: ${error}`);
    await message(lines.join("\n"), { title: "Some files were left as they were", kind: "warning" });
  }

  async function replaceMatches(scenes: api.SceneMatches[]) {
    const { replacement, ...query } = $state.snapshot(search);
    const count = scenes.reduce((n, s) => n + s.count, 0);
    if (scenes.length > 1) {
      const what = replacement ? `Replace “${query.text}” with “${replacement}”` : `Delete “${query.text}”`;
      const confirmed = await ask(
        `${what}: ${count.toLocaleString()} matches in ${scenes.length} scenes?\n\n` +
          "A snapshot of each scene is taken first, and the replace can be undone from the search panel.",
        { title: "Replace in project", kind: "warning", okLabel: "Replace", cancelLabel: "Cancel" },
      );
      if (!confirmed) return;
    }
    const files = scenes.map((s) => s.file);
    const result = await changeScenes((r) => api.replaceInScenes(r, query, replacement, files));
    if (!result) return;
    if (result.replaced.length) {
      lastReplace = {
        query,
        replacement,
        scenes: result.replaced.map(({ file, snapshot }) => ({ file, snapshot })),
      };
      notify(`Replaced ${describeReplaced(result)}.`);
    }
    await reportFailures(result);
  }

  async function undoReplace() {
    if (!lastReplace) return;
    const { query, replacement, scenes } = $state.snapshot(lastReplace);
    const result = await changeScenes((r) => api.undoReplace(r, query, replacement, scenes));
    if (!result) return;
    lastReplace = null;
    if (result.replaced.length) notify(`Put back ${describeReplaced(result)}.`);
    await reportFailures(result);
  }

  // ---- Links ---------------------------------------------------------------------

  async function refreshNotes() {
    if (!root) return;
    const projectRoot = root;
    const list = await api.listNotes(projectRoot);
    if (root !== projectRoot) return;
    noteList = list;
    // The notes view itself reports what happens to the open one.
    closeTabs(
      tabs.map((t) => t.key).filter((k) => isNote(k) && k !== openNote && !list.notes.some((n) => n.file === k)),
      true,
    );
  }

  /** Shows a note, in a tab of its own if `keep`, with `match` selected if given. */
  async function showNote(file: string, match?: api.SearchMatch, keep = false) {
    if (keep) setTabs(openTab(tabs, file, false, lastFront));
    showPlan("notes", false);
    await tick();
    await notes?.show(file, match);
    if (openNote === file) arrive();
  }

  /** Opens what a `[[link]]` refers to, offering to create a note if nothing does. */
  async function openLink(target: string) {
    if (!root) return;
    const found = resolveLink(linkTargets, target);
    if (found?.kind === "note") return showNote(found.file);
    if (found) return openScene(sceneByFile(found.file)!.id);
    const create = await ask(`There is no note or scene called “${target}”. Create a note?`, {
      title: "Open link",
      okLabel: "Create note",
      cancelLabel: "Cancel",
    });
    if (!create || !root) return;
    const slash = target.lastIndexOf("/");
    const folder = target.slice(0, Math.max(slash, 0)).replace(/^notes(\/|$)/, "");
    try {
      const note = await api.newNote(root, folder, target.slice(slash + 1));
      await showNote(note.file);
    } catch (e) {
      await message(String(e), { title: "Could not create the note", kind: "error" });
    }
  }

  let relinking: Promise<void> = Promise.resolve();

  /**
   * Runs a change to titles or their grouping, then rewrites the links it
   * would have broken or redirected. `change` may return the files it renamed.
   */
  async function keepLinks(change: () => Promise<Record<string, string> | void>) {
    const before = $state.snapshot(linkTargets);
    const renamed = (await change()) ?? {};
    const after = $state.snapshot(linkTargets);
    const projectRoot = root;
    relinking = relinking.then(async () => {
      if (!projectRoot || root !== projectRoot) return;
      try {
        await flush();
        const { changes, files } = relink(await api.listLinks(projectRoot), before, after, renamed);
        if (!changes.length) return;
        const result = await changeScenes((r) => api.rewriteLinks(r, changes, files), "Could not update links");
        if (!result) return;
        const n = result.replaced.reduce((sum, r) => sum + r.count, 0);
        if (n) notify(`Updated ${n.toLocaleString()} link${n === 1 ? "" : "s"} to match.`);
        await reportFailures(result);
      } catch (e) {
        await message(String(e), { title: "Could not update links", kind: "error" });
      }
    });
    await relinking;
  }

  // The notes and the scene details show links.
  $effect(() => {
    const projectRoot = root;
    void contentRevision;
    if (!projectRoot || !(plan === "notes" || showInspector)) return;
    let current = true;
    api.listLinks(projectRoot).then(
      (l) => current && (links = l),
      (e) => console.warn("links:", e),
    );
    return () => (current = false);
  });

  // ---- Backups ----------------------------------------------------------------

  /** When a backup was last started for the open project, in unix ms. */
  let lastBackupAt = 0;

  /** Saves everything, then backs up the open project if backups are on and it changed. */
  async function backUp() {
    if (!root || !manifest?.backup.folder) return;
    const projectRoot = root;
    const { title, backup } = manifest;
    const folder = backup.folder;
    const isCurrent = () => root === projectRoot && manifest?.backup.folder === folder;
    lastBackupAt = Date.now();
    backupsRunning++;
    try {
      await flush();
      const made = await api.backUpProject(projectRoot, folder, backupName());
      if (isCurrent()) {
        backupError = "";
        const time = new Date().toLocaleTimeString();
        backupStatus = made ? `Backed up at ${time}.` : `Checked at ${time}: nothing has changed since the last backup.`;
      }
    } catch (e) {
      if (isCurrent()) backupError = String(e);
      notify(`Could not back up “${title}”: ${e}`);
    } finally {
      backupsRunning--;
      backupRevision++;
    }
  }

  /** Called every minute. */
  function backUpIfDue() {
    const minutes = manifest?.backup.intervalMinutes ?? 0;
    if (minutes > 0 && backupsRunning === 0 && Date.now() - lastBackupAt >= minutes * 60_000) backUp();
  }

  async function setBackup(patch: Partial<api.BackupConfig>) {
    if (!manifest) return;
    Object.assign(manifest.backup, patch);
    await persistManifest();
    if (patch.folder === undefined) return;
    backupError = backupStatus = "";
    await backUp();
  }

  async function chooseBackupFolder() {
    const folder = await open({ directory: true, title: "Choose a folder to keep backups in" });
    if (typeof folder === "string") await setBackup({ folder });
  }

  /** Puts the open project's manuscript back as it was in a backup. */
  async function restoreInPlace(backup: api.Backup) {
    if (!root || !manifest) return;
    const when = formatTime(backupTime(backup.name));
    const confirmed = await ask(
      `Put “${manifest.title}” back as it was in the backup from ${when} (${backup.words.toLocaleString()} words)?\n\n` +
        "The project is backed up as it is now first. Scenes added since then move to the trash; " +
        "notes, settings, goals and writing history stay as they are.",
      { title: "Restore backup", kind: "warning", okLabel: "Restore", cancelLabel: "Cancel" },
    );
    if (!confirmed) return;
    const projectRoot = root;
    const folder = manifest.backup.folder;
    const sceneId = activeId;
    const words = sessionWords;
    let failure = "";
    restoring = true;
    locks++;
    try {
      await tick();
      if (!(await saveAll())) {
        // Reloading would save this over the restored text.
        await message("Your latest changes could not be saved, so nothing was restored.", {
          title: "Could not restore the backup",
          kind: "error",
        });
        return;
      }
      try {
        await api.restoreInPlace(projectRoot, folder, backup.name, backupName());
      } catch (e) {
        failure = String(e);
      }
      // Reloaded even on failure, in case some scenes were already replaced.
      await loadProject(projectRoot);
      sessionWords = words;
      if (sceneId && findScene(sceneId)) await selectScene(sceneId);
    } finally {
      restoring = false;
      locks--;
    }
    await tick(); // the editor couldn't take focus until now
    if (!showBackups) focusEditor();
    if (failure) await message(failure, { title: "Could not restore the backup", kind: "error" });
    else notify(`Restored the backup from ${when}. The version it replaced was backed up first.`);
  }

  /** Copies a backup into a folder the user picks and opens it as a project. */
  async function restoreCopy(path: string) {
    const target = await open({ directory: true, title: "Choose a new or empty folder for the restored project" });
    if (typeof target !== "string") return;
    try {
      await loadProject(await api.restoreBackup(path, target));
    } catch (e) {
      await message(String(e), { title: "Could not restore the backup", kind: "error" });
    }
  }

  // ---- Export -----------------------------------------------------------------

  function openExport() {
    if (!manifest || exporting) return;
    exportResult = null;
    exportError = "";
    showExport = true;
  }

  function updateExport(patch: Partial<api.ExportOptions>) {
    if (!manifest) return;
    Object.assign(manifest.export, patch);
    scheduleManifestSave();
  }

  /** Saves everything, asks where to put the file, then exports the chosen scenes. */
  async function exportManuscript() {
    if (!root || !manifest || exporting) return;
    const projectRoot = root;
    const options = $state.snapshot(manifest.export);
    const format = EXPORT_FORMATS.find((f) => f.value === options.format);
    exporting = true;
    exportResult = null;
    exportError = "";
    try {
      // Beside the project: without a folder, an AppImage's dialog starts inside the image.
      const suggested =
        exportPaths[options.format] ??
        (await join(await dirname(projectRoot), `${exportName(manifest.title)}.${format?.extension ?? options.format}`));
      const target = await save({
        title: "Export manuscript",
        defaultPath: suggested,
        filters: format && [{ name: format.name, extensions: [format.extension] }],
      });
      if (!target || root !== projectRoot) return;
      if (!(await saveAll()))
        throw new Error("Your latest changes could not be saved, so nothing was exported.");
      const result = await api.exportProject(projectRoot, options, target);
      if (root !== projectRoot) return;
      exportPaths[options.format] = result.path;
      exportResult = result;
    } catch (e) {
      if (root === projectRoot) exportError = e instanceof Error ? e.message : String(e);
    } finally {
      exporting = false;
    }
  }

  // ---- External changes -----------------------------------------------------

  let notice = $state("");
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;

  /** Shows a transient message in the status bar. */
  function notify(text: string) {
    notice = text;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = ""), 8000);
  }

  function sceneByFile(file: string) {
    return allScenes.find((s) => s.file === file) ?? null;
  }

  /** Shows a version from disk: reloads the open scene, or drops a cached one. */
  function showDiskVersion(file: string, text: string) {
    counts[file] = countWords(text);
    const scene = sceneByFile(file);
    if (scene) editor?.replace(scene.id, text);
    contentRevision++;
  }

  const changeTimers = new Map<string, ReturnType<typeof setTimeout>>();

  /** One external save emits several events; act on the last per file. */
  function onSceneChanged(change: api.SceneChanged) {
    if (change.root !== root) return;
    clearTimeout(changeTimers.get(change.file));
    changeTimers.set(
      change.file,
      setTimeout(() => {
        changeTimers.delete(change.file);
        handleExternalChange(change);
      }, 300),
    );
  }

  async function handleExternalChange({ root: changedRoot, file, words }: api.SceneChanged) {
    if (changedRoot === root && isNote(file)) {
      await refreshNotes().catch((e) => console.warn("notes:", e));
      contentRevision++;
      return;
    }
    await saves.flush(); // unsaved edits are a conflict, which asks which version to keep
    const scene = sceneByFile(file);
    if (changedRoot !== root || !scene) return; // project switched, or not one of our scenes
    contentRevision++;
    if (scene.id !== activeId) {
      counts[file] = words ?? 0;
      editor?.forget(scene.id);
      return;
    }
    if (words === null) {
      // Deleted while open: write the editor's text straight back.
      saves.put(changedRoot, file, editor?.text() ?? "");
      await flush();
      notify(`“${scene.title}” was deleted outside Talcum and has been restored.`);
      return;
    }
    if (saves.text(changedRoot, file) !== undefined) return; // could not be saved; tried again later
    const text = await api.readScene(changedRoot, file);
    if (scene.id !== activeId) return; // read again when it is opened
    const shown = editor?.text() ?? "";
    if (text === shown) return; // already showing it (e.g. a resolved conflict)
    await autoSnapshot(changedRoot, file, shown, "external");
    showDiskVersion(file, text);
    notify(`Reloaded “${scene.title}”: it was changed outside Talcum.`);
  }

  // ---- Writing history ------------------------------------------------------

  /** Word deltas not yet added to a project's history file. */
  let unrecorded: { root: string; date: string; words: number }[] = [];

  function noteUnrecorded(root: string, date: string, words: number) {
    const entry = unrecorded.find((u) => u.root === root && u.date === date);
    if (entry) entry.words += words;
    else unrecorded.push({ root, date, words });
  }

  /** Counts typed words towards the session and today (by edit, so trashing a scene doesn't count). */
  function addWords(projectRoot: string, delta: number) {
    today = localDate();
    sessionWords += delta;
    history[today] = { words: (history[today]?.words ?? 0) + delta };
    noteUnrecorded(projectRoot, today, delta);
  }

  async function flushHistory() {
    const batch = unrecorded;
    unrecorded = [];
    for (const u of batch) {
      if (u.words === 0) continue;
      try {
        await api.recordWords(u.root, u.date, u.words);
        historyError = "";
      } catch (e) {
        noteUnrecorded(u.root, u.date, u.words); // retried on the next flush
        historyError = String(e);
      }
    }
  }

  let manifestTimer: ReturnType<typeof setTimeout> | undefined;
  let manifestDirty = false;
  /** The last manifest save, with its error or "". They run one at a time. */
  let manifestSaving: Promise<string> = Promise.resolve("");

  /** Debounced manifest save, for edits made while typing (e.g. a synopsis). */
  function scheduleManifestSave() {
    manifestDirty = true;
    manifestSave = { status: "pending", error: "" };
    clearTimeout(manifestTimer);
    manifestTimer = setTimeout(flushManifest, SAVE_DELAY_MS);
  }

  async function flushManifest() {
    if (manifestDirty) await persistManifest();
    else await manifestSaving;
  }

  // ---- Spellcheck -------------------------------------------------------------

  async function activateSpellcheck() {
    if (!root || !manifest) return;
    try {
      await api.activateSpellcheck(root, manifest.settings.language);
    } catch (e) {
      console.warn("spellcheck:", e);
    }
  }

  async function setDictionary(words: string[]) {
    if (!root) return;
    try {
      dictionary = await api.writeDictionary(root, words);
    } catch (e) {
      await message(String(e), { title: "Could not save the project dictionary", kind: "error" });
    }
  }

  /** Picks up words added with the webview's "Learn Spelling". */
  async function syncLearnedWords() {
    try {
      const words = await api.syncLearnedWords();
      if (words) dictionary = words;
    } catch (e) {
      console.warn("spellcheck:", e);
    }
  }

  async function persistManifest() {
    clearTimeout(manifestTimer);
    manifestDirty = false;
    if (!root || !manifest) return;
    const [projectRoot, current] = [root, $state.snapshot(manifest)];
    manifestSave = { status: "saving", error: "" };
    const saving = manifestSaving.then(async () => {
      const error = await api.saveManifest(projectRoot, current).then(
        () => "",
        (e) => String(e),
      );
      if (saving !== manifestSaving) return error; // a newer one is waiting
      if (error) manifestSave = { status: "error", error };
      else {
        contentRevision++;
        savedAt = Date.now();
        manifestSave = { status: manifestDirty ? "pending" : "saved", error: "" };
      }
      return error;
    });
    manifestSaving = saving;
    const error = await saving;
    if (error) await message(error, { title: "Could not save project", kind: "error" });
  }

  // ---- Project & scene loading ---------------------------------------------

  /** Saves everything and returns to the welcome screen; the next launch starts there too. */
  async function closeProject() {
    if (!root || !(await savedOrAbandoned())) return;
    backUp(); // finishes in the background
    saves.clear();
    cancelReview();
    reviews = null;
    localStorage.removeItem(LAST_PROJECT_KEY);
    root = null;
    manifest = null;
    activeId = null;
    tabs = [];
    openNote = lastFront = null;
    counts = {};
    history = {};
    dictionary = [];
    sessionSnapshots = new Set();
    snapshotText = null;
    showGoals = showInspector = showSettings = showTrash = showBackups = showSearch = showExport = showAiSettings = false;
    exportPaths = {};
    plan = null;
    notesMounted = false;
    manifestSave = { status: "saved", error: "" };
    lastReplace = null;
    backupError = backupStatus = "";
    await getCurrentWindow().setTitle("Talcum");
  }

  /** Opens a project asked for from outside, e.g. in the file manager. */
  async function openRequested() {
    // Not while a dialog, import or replacement is working on the open project: it stays
    // requested, and asking again retries.
    if (importing || importBusy || exporting || locks) {
      notify("Finish what is open before opening another project.");
      return;
    }
    const path = await api.takeRequestedProject();
    if (!path || path === root) return;
    await loadProject(path);
  }

  async function toggleMenuEntry() {
    const add = !inMenu;
    try {
      await api.setMenuEntry(add);
      inMenu = add;
      notify(add ? "Talcum is now in the applications menu." : "Talcum was removed from the applications menu.");
    } catch (e) {
      await message(String(e), { title: "Could not change the applications menu", kind: "error" });
    }
  }

  /** Reads what is needed to show a project, leaving the open one as it is. */
  async function readProject(path: string) {
    const project = await api.openProject(path);
    let history: Record<string, api.DayStats> = {};
    let historyError = "";
    try {
      history = (await api.readHistory(project.root)).days;
    } catch (e) {
      historyError = String(e);
      await message(`Words written won't be recorded until this is fixed.\n\n${e}`, {
        title: "Could not read writing history",
        kind: "warning",
      });
    }
    let reviewsError = "";
    const reviews = await api.readReviews(project.root).catch((e) => {
      reviewsError = `Earlier reviews could not be read, so new ones can't be saved: ${e}`;
      return null;
    });
    return { project, history, historyError, reviews, reviewsError };
  }

  async function loadProject(path: string) {
    if (!(await savedOrAbandoned())) return;
    backUp(); // the project being left; finishes in the background
    let loaded: Awaited<ReturnType<typeof readProject>>;
    try {
      locks++;
      try {
        await tick();
        loaded = await readProject(path);
        await saves.flush(); // so that nothing is still being saved
      } finally {
        locks--;
      }
    } catch (e) {
      if (api.isBackup(e)) {
        const restore = await ask(
          "This folder is a backup. To keep it intact, Talcum doesn't open backups directly.\n\n" +
            "Restore it into a new folder and open that?",
          { title: "Open a backup", okLabel: "Choose a folder…", cancelLabel: "Cancel" },
        );
        if (restore) await restoreCopy(path);
        return;
      }
      localStorage.removeItem(LAST_PROJECT_KEY);
      await message(String(e), { title: "Could not open project", kind: "error" });
      if (root) focusEditor(); // it lost focus while locked
      return;
    }
    const { project } = loaded;
    ({ history, historyError, reviews, reviewsError } = loaded);
    cancelReview();
    reviewFailure = null;
    project.manifest.settings = normalize(project.manifest.settings);
    saves.clear(); // only what the user chose to go on without
    root = project.root;
    manifest = project.manifest;
    activeId = null; // a copy of the project has the same ids, but the editor still shows the old text
    counts = project.wordCounts;
    folded = loadFolded(project.root);
    tabs = [];
    openNote = lastFront = null;
    sessionWords = 0;
    sessionSnapshots = new Set();
    snapshotText = null;
    today = localDate();
    dictionary = await api.readDictionary(project.root).catch((e) => {
      console.warn("spellcheck:", e);
      return [];
    });
    noteList = { folders: [], notes: [] };
    links = [];
    await refreshNotes().catch((e) => console.warn("notes:", e));
    await activateSpellcheck();
    await api.watchProject(project.root).catch((e) => console.warn("watch:", e));
    showGoals = false;
    showSettings = false;
    showTrash = false;
    showBackups = false;
    showExport = false;
    exportPaths = {};
    plan = null;
    notesMounted = false;
    manifestSave = { status: "saved", error: "" };
    savedAt = null;
    backupError = backupStatus = "";
    lastReplace = null;
    localStorage.setItem(LAST_PROJECT_KEY, project.root);
    await getCurrentWindow().setTitle(`${project.manifest.title} — Talcum`);
    await tick(); // let the editor mount
    editor?.reset();
    await restoreTabs(project.root);
    backUp(); // not awaited: may be slow
  }

  async function chooseProject() {
    const dir = await open({ directory: true, title: "Open or create a project folder" });
    if (typeof dir === "string") await loadProject(dir);
  }

  async function chooseImport() {
    const file = await open({
      title: "Import a markdown manuscript",
      filters: [{ name: "Markdown", extensions: ["md", "markdown", "txt"] }],
    });
    if (typeof file === "string") await previewImport(file);
  }

  async function chooseImportFolder() {
    const folder = await open({ directory: true, title: "Import a folder of markdown files" });
    if (typeof folder === "string") await previewImport(folder);
  }

  /** Shows what importing a file or folder would create, divided as detected or as given. */
  async function previewImport(source: string, split?: api.ImportSplit) {
    importBusy = true;
    try {
      importing = { source, preview: await api.previewImport(source, split) };
    } catch (e) {
      await message(String(e), { title: "Could not import this", kind: "error" });
    } finally {
      importBusy = false;
    }
  }

  async function runImport(title: string) {
    if (!importing) return;
    const target = await open({ directory: true, title: "Choose a new or empty folder for the project" });
    if (typeof target !== "string") return;
    importBusy = true;
    try {
      const projectRoot = await api.importMarkdown(
        importing.source,
        target,
        title,
        $state.snapshot(importing.preview.split),
      );
      importing = null;
      await loadProject(projectRoot);
    } catch (e) {
      await message(String(e), { title: "Import failed", kind: "error" });
    } finally {
      importBusy = false;
    }
  }

  /** Numbers scene selections, so a slow one can't override a newer one. */
  let selection = 0;

  /** Opens a scene in the editor, unfolding its chapter in the binder unless `reveal` is off. */
  async function selectScene(id: string, reveal = true) {
    const current = ++selection;
    if (reveal) revealScene(id);
    if (!root || id === activeId) return;
    await flush();
    const found = findScene(id);
    if (!found || current !== selection) return;
    const { file } = found.scene;
    // Text that could not be saved comes first. The file isn't read then, which would hide a conflict.
    const text = saves.text(root, file) ?? (await api.readScene(root, file));
    if (current !== selection) return;
    activeId = id;
    editor?.load(id, text, plan === null);
    counts[file] = countWords(text); // may have changed on disk unnoticed
    if (plan === null) arrive();
  }

  /** Focuses the scene or note being written, e.g. after closing a dialog. */
  function focusEditor() {
    if (plan === "notes") notes?.focus();
    else editor?.focus();
  }

  /** Counts changes of view, so a scene that is slow to open doesn't come back over a newer one. */
  let navigation = 0;

  /**
   * Selects a scene and shows it in the editor, leaving the corkboard, outline
   * or notes. With `keep`, it gets a tab of its own.
   */
  async function openScene(id: string, keep = false) {
    const current = ++navigation;
    if (keep) setTabs(openTab(tabs, id, false, lastFront));
    await selectScene(id);
    if (current === navigation && plan) await closePlan();
  }

  async function closePlan() {
    navigation++;
    plan = null;
    arrive();
    await tick(); // the editor can't take focus while hidden
    focusEditor();
  }

  /** With `settled` off, for notes, the note to show is still to be opened. */
  function showPlan(view: OverlayView, settled = true) {
    if (!manifest) return;
    navigation++;
    if (view === "notes") notesMounted = true;
    if (view === "statistics") today = localDate(); // else only updated by typing
    plan = view;
    if (settled) arrive();
  }

  function togglePlan(view: OverlayView) {
    if (plan === view) closePlan();
    else showPlan(view);
  }

  function closeSearch() {
    showSearch = false;
    focusEditor();
  }

  /** Switches to a view from the rail. The manuscript comes with its binder, so search makes way. */
  function showView(view: RailView) {
    if (view !== "manuscript") return showPlan(view);
    showSearch = false;
    closePlan();
  }

  /** Whether the AppImage is in the applications menu; null if this isn't one. */
  let inMenu = $state<boolean | null>(null);
  const menuEntryLabel = $derived(inMenu ? "Remove from applications menu" : "Add to applications menu");

  const projectMenu: MenuItem[] = $derived([
    { label: "Open project…", keys: "Ctrl+O", action: chooseProject },
    { label: "Import markdown file…", keys: "Ctrl+Shift+O", action: chooseImport },
    { label: "Import markdown folder…", action: chooseImportFolder },
    { label: "Export manuscript…", keys: "Ctrl+Shift+E", action: () => openExport() },
    { label: "Trash…", separated: true, action: () => (showTrash = true) },
    { label: "Backups…", action: () => (showBackups = true) },
    { label: "Close project", keys: "Ctrl+Shift+W", separated: true, action: () => closeProject() },
    ...(inMenu === null ? [] : [{ label: menuEntryLabel, separated: true, action: () => toggleMenuEntry() }]),
  ]);

  // ---- Tabs -----------------------------------------------------------------

  /** The tab last on screen, also while the corkboard or another view covers it. */
  let lastFront: string | null = null;

  function setTabs(next: Tab[]) {
    tabs = next;
    if (root) saveTabs(root, tabs, lastFront);
  }

  /** Gives the scene or note now on screen a tab, temporary unless it has one already. */
  function arrive() {
    if (!front) return;
    const next = openTab(tabs, front, true, lastFront);
    lastFront = front;
    setTabs(next);
  }

  function keep(key: string) {
    const next = keepTab(tabs, key);
    if (next !== tabs) setTabs(next);
  }

  /** The tab being switched to, while its text loads. */
  let switchingTo: string | null = null;

  async function selectTab(key: string) {
    if (key === front && !switchingTo) return focusEditor();
    switchingTo = key;
    try {
      await (isNote(key) ? showNote(key) : openScene(key));
    } finally {
      if (switchingTo === key) switchingTo = null;
    }
  }

  function cycleTabs(delta: number) {
    if (!canUseTabs() || !tabViews.length) return;
    const at = tabViews.findIndex((t) => t.key === (switchingTo ?? front));
    const to = at < 0 ? 0 : (at + delta + tabViews.length) % tabViews.length;
    selectTab(tabViews[to].key);
  }

  /** Whether the tab shortcuts apply: not with a dialog over the tabs, or a view that hides them. */
  function canUseTabs() {
    return !!manifest && !replacing && (plan === null || plan === "notes") && !document.querySelector('[role="dialog"]');
  }

  /**
   * Closes tabs. If one of them is on screen, its neighbour opens; with
   * `sameView`, only if that is of the same kind, scene or note.
   */
  async function closeTabs(keys: string[], sameView = false) {
    if (!keys.length) return;
    const closing = new Set(keys);
    const isScene = (key: string) => !isNote(key);
    const kind = plan === "notes" ? isNote : isScene;
    const next = front && closing.has(front) ? neighbour(tabs, front, closing, sameView ? kind : undefined) : null;
    // What the other view shows when it is returned to.
    const scene = activeId && neighbour(tabs, activeId, closing, isScene);
    const note = openNote && neighbour(tabs, openNote, closing, isNote);
    const closed = (key: string | null) => key !== null && closing.has(key) && !tabs.some((t) => t.key === key);
    setTabs(tabs.filter((t) => !closing.has(t.key)));
    if (next) await selectTab(next);
    if (closed(activeId)) {
      if (scene) await selectScene(scene, false);
      else await clearScene();
    }
    if (closed(openNote)) {
      if (note) await notes?.show(note);
      else {
        notes?.close();
        openNote = null;
      }
    }
  }

  /** Leaves no scene open. */
  async function clearScene() {
    const current = ++selection;
    await flush();
    if (current === selection) activeId = null;
  }

  /** Reopens the tabs the project was left with, or else its first scene. */
  async function restoreTabs(projectRoot: string) {
    const saved = loadTabs(projectRoot);
    const exists = (key: string) =>
      isNote(key) ? noteList.notes.some((n) => n.file === key) : allScenes.some((s) => s.id === key);
    tabs = saved.tabs.filter((t) => exists(t.key));
    const target = tabs.find((t) => t.key === saved.front)?.key ?? tabs[0]?.key;
    if (target && isNote(target)) {
      const scene = neighbour(tabs, target, new Set(), (key) => !isNote(key));
      lastFront = target;
      plan = "notes"; // from the start, so the scene behind it doesn't show first
      if (scene) await selectScene(scene, false);
      return showNote(target);
    }
    const id = target ?? allScenes[0]?.id;
    if (!id) return;
    await selectScene(id, false); // leave the binder folded as it was
    await tick(); // the editor was hidden until now, so it couldn't take focus
    focusEditor();
  }

  // ---- Binder operations ----------------------------------------------------

  function setFolded(ids: string[]) {
    folded = ids;
    if (root && manifest) saveFolded(root, ids, manifest);
  }

  function revealScene(id: string) {
    const chapterId = findScene(id)?.chapter.id;
    const around = chapterId === SKETCHES ? [SKETCHES] : [BOOK, chapterId];
    if (folded.some((f) => around.includes(f))) setFolded(folded.filter((f) => !around.includes(f)));
  }

  /** Adds a scene to a chapter or the sketches, at the end or at position `si`, and opens it. */
  async function addScene(ci: number, si?: number) {
    if (!root || !manifest) return;
    const chapter = groupAt(manifest, ci);
    const title = ci === SKETCHES_AT ? sketchTitle(manifest) : `Scene ${chapter.scenes.length + 1}`;
    const scene = await api.newScene(root, title);
    // Another scene may have this title: links to it must not end up here.
    await keepLinks(async () => {
      chapter.scenes.splice(si ?? chapter.scenes.length, 0, scene);
      counts[scene.file] = 0;
      await persistManifest();
    });
    await selectScene(scene.id);
  }

  /** Starts a sketch, ready to type in whatever view is on screen. */
  async function addSketch() {
    await addScene(SKETCHES_AT);
    if (plan) await closePlan();
  }

  /** The chapters to put the open sketch in, or the sketches to pull in after the open scene. */
  let placeMenu = $state.raw<{ items: MenuItem[]; top: number; left: number; opener: HTMLElement } | null>(null);

  function togglePlaceMenu(opener: HTMLElement) {
    if (placeMenu || !manifest || !active) {
      placeMenu = null;
      return;
    }
    const { ci, si } = active;
    const items =
      ci === SKETCHES_AT
        ? manifest.chapters.map(({ title, scenes }, to) => ({
            label: title,
            action: () => dropScene(ci, si, to, scenes.length),
          }))
        : manifest.sketches.map(({ id, title }, from) => ({
            label: title,
            action: async () => {
              await dropScene(SKETCHES_AT, from, ci, si + 1);
              await selectScene(id);
            },
          }));
    const r = opener.getBoundingClientRect();
    placeMenu = { items, top: r.bottom + 4, left: r.left, opener };
  }

  async function addChapter() {
    if (!root || !manifest) return;
    const { chapters } = manifest;
    const scene = await api.newScene(root, "Scene 1");
    const id = await api.generateId();
    // A sketch may have this title: links to it must not end up here.
    await keepLinks(async () => {
      chapters.push({ id, title: `Chapter ${chapters.length + 1}`, scenes: [scene] });
      counts[scene.file] = 0;
      await persistManifest();
    });
    await selectScene(scene.id);
  }

  async function renameProject(title: string) {
    if (!manifest) return;
    manifest.title = title;
    await getCurrentWindow().setTitle(`${title} — Talcum`);
    await persistManifest();
  }

  async function setGoals(goals: Goals) {
    if (!manifest) return;
    showGoals = false;
    Object.assign(manifest, goals);
    await persistManifest();
  }

  function updateSettings(patch: Partial<api.Settings>) {
    if (!manifest) return;
    Object.assign(manifest.settings, patch);
    scheduleManifestSave();
    if ("language" in patch) activateSpellcheck();
  }

  function updateScene(id: string, patch: Partial<api.SceneMeta>) {
    const found = findScene(id);
    if (!found) return;
    Object.assign(found.scene, patch);
    scheduleManifestSave();
  }

  async function renameChapter(ci: number, title: string) {
    await keepLinks(async () => {
      manifest!.chapters[ci].title = title;
      await persistManifest();
    });
  }

  /** Renames "Chapter N" chapters to match their order, which stays as it is. */
  async function renumberChapters() {
    const { chapters } = manifest!;
    const titles = renumbered(chapters.map((c) => c.title));
    const changed = titles.filter((title, ci) => title !== chapters[ci].title).length;
    if (!changed) return;
    notify(`Renumbered ${changed} chapter${changed === 1 ? "" : "s"}.`);
    await keepLinks(async () => {
      titles.forEach((title, ci) => (chapters[ci].title = title));
      await persistManifest();
    });
  }

  async function renameScene(ci: number, si: number, title: string) {
    await keepLinks(async () => {
      groupAt(manifest!, ci).scenes[si].title = title;
      await persistManifest();
    });
  }

  async function moveChapter(ci: number, delta: number) {
    const chapters = manifest!.chapters;
    const target = ci + delta;
    if (target < 0 || target >= chapters.length) return;
    await keepLinks(async () => {
      [chapters[ci], chapters[target]] = [chapters[target], chapters[ci]];
      await persistManifest();
    });
  }

  /** Moves a scene within its chapter, spilling into the neighbouring chapter at the edges, or a sketch within its list. */
  async function moveScene(ci: number, si: number, delta: number) {
    const chapters = manifest!.chapters;
    let tci = ci;
    let tsi = si + delta;
    if (ci === SKETCHES_AT) {
      if (tsi >= 0 && tsi < manifest!.sketches.length) await dropScene(ci, si, ci, delta > 0 ? tsi + 1 : tsi);
      return;
    }
    if (tsi < 0) {
      tci = ci - 1;
      tsi = tci >= 0 ? chapters[tci].scenes.length : 0;
    } else if (tsi >= chapters[ci].scenes.length) {
      tci = ci + 1;
      tsi = 0;
    }
    if (tci < 0 || tci >= chapters.length) return;
    await keepLinks(async () => {
      const [scene] = chapters[ci].scenes.splice(si, 1);
      chapters[tci].scenes.splice(tsi, 0, scene);
      revealScene(scene.id);
      await persistManifest();
    });
  }

  async function dropChapter(from: number, to: number) {
    const chapters = manifest!.chapters;
    if (to === from || to === from + 1) return;
    await keepLinks(async () => {
      const [chapter] = chapters.splice(from, 1);
      chapters.splice(to > from ? to - 1 : to, 0, chapter);
      await persistManifest();
    });
  }

  /** Moves a scene to before scene `toSi` of a chapter, or likewise from or to the sketches. */
  async function dropScene(fromCi: number, fromSi: number, toCi: number, toSi: number) {
    const from = groupAt(manifest!, fromCi).scenes;
    const to = groupAt(manifest!, toCi);
    if (fromCi === toCi && (toSi === fromSi || toSi === fromSi + 1)) return;
    await keepLinks(async () => {
      const [scene] = from.splice(fromSi, 1);
      to.scenes.splice(fromCi === toCi && toSi > fromSi ? toSi - 1 : toSi, 0, scene);
      if ((fromCi === SKETCHES_AT) !== (toCi === SKETCHES_AT)) {
        revealScene(scene.id);
        notify(`Moved “${scene.title}” to ${to.title}.`);
      }
      await persistManifest();
    });
  }

  /** Moves scenes to the trash and out of the manifest, one by one: if one fails, the others are still right. */
  async function trash(sceneIds: string[]) {
    if (!root || !manifest) return;
    const projectRoot = root;
    const wasActive = activeId !== null && sceneIds.includes(activeId);
    await flush();
    // Before any is removed, so that restoring puts them back in this order.
    const places = sceneIds.map(findScene).filter((p) => p !== null);
    if (places.some((p) => saves.text(projectRoot, p.scene.file) !== undefined)) {
      throw new Error("The latest changes could not be saved, so nothing was moved to the trash.");
    }
    await closeTabs(sceneIds, true);
    try {
      for (const { ci, si, chapter, scene } of places) {
        await api.trashScene(projectRoot, scene.file, {
          scene: $state.snapshot(scene),
          chapterId: chapter.id,
          chapterTitle: chapter.title,
          chapterIndex: Math.max(ci, 0), // sketches go by their id
          sceneIndex: si,
        });
        const { scenes } = chapter;
        scenes.splice(scenes.findIndex((s) => s.id === scene.id), 1);
        delete counts[scene.file];
        editor?.forget(scene.id);
      }
    } finally {
      await persistManifest();
    }
    if (wasActive && !activeId && allScenes.length) await selectScene(allScenes[0].id);
  }

  /**
   * Moves a trash item back: a note to its folder, a scene where it was, anything else as a new scene.
   * Not through `keepLinks`: trashing left the links alone, so they find it again as they are.
   */
  async function restoreFromTrash(item: api.TrashItem) {
    if (!root || !manifest) return;
    await flush();
    if (item.kind === "note") {
      const file = await api.restoreNote(root, item.name);
      await showNote(file);
      notify(`Restored the note “${item.label}” from the trash.`);
      return;
    }
    const restored = await api.restoreTrash(root, item.name);
    const scene = restored.scene;
    if (allScenes.some((s) => s.id === scene.id)) scene.id = await api.generateId();
    const chapters = manifest.chapters;
    const origin = restored.origin;
    if (restored.kind === "scene" && origin) {
      const chapter = groups.find((c) => c.id === origin.chapterId);
      if (chapter) {
        chapter.scenes.splice(Math.min(origin.sceneIndex, chapter.scenes.length), 0, scene);
      } else {
        // Its chapter was deleted too: bring that back, with the same id so later restores join it.
        const recreated = { id: origin.chapterId, title: origin.chapterTitle, scenes: [scene] };
        chapters.splice(Math.min(origin.chapterIndex, chapters.length), 0, recreated);
      }
    } else {
      const source = restored.sceneFile ? findScene(sceneByFile(restored.sceneFile)?.id ?? null) : null;
      if (restored.kind === "version" || restored.kind === "snapshot") {
        const what =
          restored.kind === "snapshot" ? "snapshot" : restored.label === "disk" ? "disk version" : "your version";
        scene.title = source ? `${source.scene.title} (${what})` : `Restored ${what}`;
      }
      if (source) {
        source.chapter.scenes.splice(source.si + 1, 0, scene);
      } else if (chapters.length) {
        chapters[chapters.length - 1].scenes.push(scene);
      } else {
        chapters.push({ id: await api.generateId(), title: "Restored", scenes: [scene] });
      }
    }
    counts[scene.file] = item.words;
    await persistManifest();
    await selectScene(scene.id);
    notify(`Restored “${scene.title}” from the trash.`);
  }

  async function deleteScene(ci: number, si: number) {
    const scene = groupAt(manifest!, ci).scenes[si];
    if (!(await ask(`Move “${scene.title}” to the project trash?`, { kind: "warning" }))) return;
    await trash([scene.id]);
  }

  async function deleteChapter(ci: number) {
    const chapter = manifest!.chapters[ci];
    const n = chapter.scenes.length;
    const prompt = `Move “${chapter.title}” and its ${n} scene${n === 1 ? "" : "s"} to the project trash?`;
    if (!(await ask(prompt, { kind: "warning" }))) return;
    await trash(chapter.scenes.map((s) => s.id));
    manifest!.chapters.splice(ci, 1);
    await persistManifest();
  }

  // ---- App lifecycle --------------------------------------------------------

  // Keys and descriptions live in shortcuts.ts, which the F1 dialog lists.
  const shortcutActions: Record<ShortcutId, () => void> = {
    help: () => (showShortcuts = !showShortcuts),
    open: chooseProject,
    import: chooseImport,
    export: () => (showExport ? !exporting && (showExport = false) : openExport()),
    close: closeProject,
    sketch: () => !replacing && addSketch(),
    save: saveAll,
    snapshot: takeSnapshot,
    snapshots: toggleSnapshots,
    search: openSearch,
    corkboard: () => togglePlan("corkboard"),
    outline: () => togglePlan("outline"),
    settings: () => manifest && (showSettings = !showSettings),
    nextTab: () => cycleTabs(1),
    previousTab: () => cycleTabs(-1),
    closeTab: () => front && canUseTabs() && closeTabs([front]),
    binder: () => (showBinder = !showBinder),
    notes: () => togglePlan("notes"),
    statistics: () => togglePlan("statistics"),
    inspector: () => toggleSide("details"),
    review: () => toggleSide("review"),
    typewriter: () => (typewriter = !typewriter),
    focus: () => (focusMode = !focusMode),
  };

  let reporting = false;

  /** Reports what no one else did, such as a scene that can't be read or moved; one at a time. */
  async function onUnhandled({ reason }: PromiseRejectionEvent) {
    if (reporting) return;
    reporting = true;
    const text = reason instanceof Error ? reason.message : String(reason);
    await message(text, { title: "Something went wrong", kind: "error" }).catch(() => {});
    reporting = false;
  }

  function onKeydown(e: KeyboardEvent) {
    const id = matchShortcut(e);
    if (!id) return;
    e.preventDefault();
    if (!locks) shortcutActions[id]();
  }

  // Apply appearance settings whenever they change (defaults on the welcome screen).
  $effect(() => {
    applySettings(manifest ? $state.snapshot(manifest.settings) : null);
    tick().then(() => {
      editor?.refresh();
      notes?.refresh();
    });
  });

  // The dialogs too, which are outside the page's own element.
  $effect(() => {
    document.body.inert = locks > 0;
  });

  onMount(() => {
    api.spellLanguages().then(
      (l) => (spell = l),
      (e) => console.warn("spellcheck:", e),
    );
    api.aiConfig().then(
      (c) => (aiConfig = c),
      (e) => console.warn("ai:", e),
    );
    const unlistenChanges = api.onSceneChanged(onSceneChanged);
    const unwatchTheme = onSystemThemeChange(() => applySettings(manifest ? $state.snapshot(manifest.settings) : null));
    api.menuEntry().then((entry) => (inMenu = entry));
    // One at a time: loading a project has several steps.
    let opening = api.takeRequestedProject().then(async (requested) => {
      const path = requested ?? localStorage.getItem(LAST_PROJECT_KEY);
      if (path) await loadProject(path);
    });
    const unlistenOpen = api.onOpenProject(() => (opening = opening.catch(() => {}).then(openRequested)));
    // Make sure the last keystrokes hit the disk before the window closes.
    const unlisten = getCurrentWindow().onCloseRequested(async (event) => {
      if (restoring) {
        const leave = await ask("A backup is being restored. If you close Talcum now, only some scenes may be restored.", {
          title: "Restoring a backup",
          kind: "warning",
          okLabel: "Close anyway",
          cancelLabel: "Keep restoring",
        });
        if (!leave) return event.preventDefault();
      }
      if (!(await savedOrAbandoned())) return event.preventDefault();
      await Promise.race([backUp(), new Promise((done) => setTimeout(done, CLOSE_BACKUP_MS))]);
    });
    // Roll "today" over at midnight even if nothing is typed.
    const clock = setInterval(() => {
      today = localDate();
      backUpIfDue();
    }, 60_000);
    return () => {
      unlistenChanges.then((f) => f());
      unlistenOpen.then((f) => f());
      unwatchTheme();
      clearInterval(clock);
      unlisten.then((f) => f());
    };
  });
</script>

<!-- Saves on losing focus too: quitting from the Dock on macOS doesn't close the window. -->
<!-- A file dropped anywhere but on the text must not make the webview open it in place of Talcum. -->
<svelte:window
  onkeydown={onKeydown}
  onunhandledrejection={onUnhandled}
  onblur={() => flush()}
  ondragover={(e) => e.dataTransfer?.types.includes("Files") && e.preventDefault()}
  ondrop={(e) => e.dataTransfer?.types.includes("Files") && e.preventDefault()}
/>

{#snippet stat(label: string, value: number, goal: number | null, signed: boolean)}
  <span
    class="stat"
    title={goal
      ? `${Math.floor(progress(value, goal) * 100)}% — ${Math.max(goal - value, 0).toLocaleString()} words to go`
      : undefined}
  >
    {label}
    {signed && value >= 0 ? "+" : ""}{value.toLocaleString()}{#if goal} / {goal.toLocaleString()}{/if}
    {#if goal}
      <span class={["bar", { done: progress(value, goal) >= 1 }]} style:--progress={progress(value, goal)}></span>
    {/if}
  </span>
{/snippet}

{#snippet sceneHeading()}
  {#if active}
    {#key active.scene.id}
      <SceneHeading
        id={active.scene.id}
        title={active.scene.title}
        chapterTitle={active.chapter.title}
        position={active.ci === SKETCHES_AT ? null : active.si + 1}
        pov={active.scene.pov}
        words={counts[active.scene.file] ?? 0}
        dimmed={focusMode}
        onRename={(id, title) => {
          const found = findScene(id);
          if (found) renameScene(found.ci, found.si, title);
        }}
        onDone={focusEditor}
      />
    {/key}
  {/if}
{/snippet}

{#snippet nextScene()}
  {#if active && manifest}
    {const sketch = $derived(active.ci === SKETCHES_AT)}
    {#if !sketch}
      <button
        class="next-scene"
        title="Add a scene after this one"
        onclick={() => active && addScene(active.ci, active.si + 1)}
      >
        ＋ New scene
      </button>
    {/if}
    {#if sketch ? manifest.chapters.length : manifest.sketches.length}
      <button
        class="next-scene"
        title={sketch ? "Give this sketch a place in the book" : "Put a sketch after this scene"}
        aria-haspopup="menu"
        aria-expanded={placeMenu !== null}
        onclick={(e) => togglePlaceMenu(e.currentTarget)}
      >
        {sketch ? "Move to chapter…" : "＋ Pull from sketches"}
      </button>
    {/if}
  {/if}
{/snippet}

{#if placeMenu}
  <Menu {...placeMenu} onClose={() => (placeMenu = null)} />
{/if}

{#if root && manifest}
  <div
    class="app"
    style:grid-template-columns={[
      showBinder && "44px",
      showSearch ? "320px" : showBinder && plan !== "notes" && "260px",
      "1fr",
      showInspector && active && !sceneHidden && "300px",
    ]
      .filter(Boolean)
      .join(" ")}
  >
    {#if showBinder}
      <Rail
        view={plan ?? "manuscript"}
        searching={showSearch}
        {projectMenu}
        inert={replacing}
        onView={showView}
        onSearch={() => (showSearch ? closeSearch() : openSearch())}
        onShortcuts={() => (showShortcuts = true)}
        onSettings={() => (showSettings = true)}
      />
    {/if}
    {#if showSearch}
      <SearchPanel
        bind:this={searchPanel}
        {root}
        {search}
        titles={Object.fromEntries(
          groups.flatMap((c) => c.scenes.map((s) => [s.file, { chapter: c.title, scene: s.title }])),
        )}
        revision={contentRevision}
        busy={replacing}
        undoLabel={lastReplace
          ? `Undo replacing “${lastReplace.query.text}” with “${lastReplace.replacement}” in ${lastReplace.scenes.length} scene${lastReplace.scenes.length === 1 ? "" : "s"}`
          : ""}
        onUpdate={(patch) => Object.assign(search, patch)}
        onOpen={openMatch}
        onReplace={replaceMatches}
        onUndo={undoReplace}
        onClose={closeSearch}
      />
    {:else if showBinder && plan !== "notes"}
      <Binder
        {manifest}
        {activeId}
        {counts}
        {folded}
        onFold={setFolded}
        onSelect={openScene}
        onAddScene={addScene}
        onAddChapter={addChapter}
        onAddSketch={addSketch}
        onRenameProject={renameProject}
        onRenameChapter={renameChapter}
        onRenumberChapters={renumberChapters}
        onRenameScene={renameScene}
        onMoveChapter={moveChapter}
        onMoveScene={moveScene}
        onDropChapter={dropChapter}
        onDropScene={dropScene}
        onDeleteChapter={deleteChapter}
        onDeleteScene={deleteScene}
      />
    {/if}

    <main class={{ tabbed: showBinder }} inert={replacing}>
      {#if showBinder && (plan === null || plan === "notes")}
        <div class={["tab-strip", { "beside-list": plan === "notes" }]}>
          <Tabs
            tabs={tabViews}
            active={front}
            onSelect={selectTab}
            onKeep={keep}
            onClose={closeTabs}
            onMove={(from, to) => {
              const { key } = tabViews[from];
              const at = (k: string | undefined) => (k ? tabs.findIndex((t) => t.key === k) : tabs.length);
              setTabs(moveTab(tabs, at(key), at(tabViews[to]?.key)));
            }}
          />
        </div>
      {/if}
      <div class={["editor-host", { covered: plan || !active }]} inert={plan !== null || !active}>
        <Editor
          bind:this={editor}
          onChange={onEdit}
          {typewriter}
          focusUnit={focusMode ? (manifest.settings.focusUnit as FocusUnit) : null}
          preview={manifest.settings.livePreview}
          links={linkTargets}
          onOpenLink={openLink}
          above={manifest.settings.sceneHeading ? sceneHeading : undefined}
          below={manifest.settings.sceneHeading ? nextScene : undefined}
        />
      </div>
      {#if notesMounted}
        {#key root}
          <Notes
            bind:this={notes}
            {root}
            visible={plan === "notes"}
            {typewriter}
            focusUnit={focusMode ? (manifest.settings.focusUnit as FocusUnit) : null}
            preview={manifest.settings.livePreview}
            list={noteList}
            targets={linkTargets}
            {links}
            onRefresh={refreshNotes}
            onRename={keepLinks}
            onOpenLink={openLink}
            onOpenAt={openMatch}
            onSelect={(file, keep) => showNote(file, undefined, keep)}
            onOpened={(file) => {
              openNote = file;
              arrive();
            }}
            {saves}
            onChange={saveSoon}
            onEdited={keep}
            onRenamed={(from, to) => {
              if (openNote === from) openNote = to;
              if (lastFront === from) lastFront = to;
              setTabs(tabs.map((t) => (t.key === from ? { key: to, temporary: false } : t)));
            }}
            onGone={(file) => closeTabs([file], true)}
            onNotify={notify}
            onClose={closePlan}
          />
        {/key}
      {/if}
      {#if plan === "corkboard" || plan === "outline"}
        <Planner
          view={plan}
          {manifest}
          {activeId}
          {counts}
          onView={(view) => (plan = view)}
          onSelect={selectScene}
          onOpen={openScene}
          onUpdate={updateScene}
          onRenameChapter={renameChapter}
          onRenameScene={renameScene}
          onDropScene={dropScene}
          onAddScene={addScene}
          onAddChapter={addChapter}
          onClose={closePlan}
        />
      {:else if plan === "statistics"}
        <Statistics
          {manifest}
          {counts}
          {history}
          {today}
          error={historyError}
          onSetGoals={() => (showGoals = true)}
          onClose={closePlan}
        />
      {:else if !active && plan === null}
        <div class="empty-msg">
          {allScenes.length ? "No scene is open. Choose one in the binder." : "Add a chapter to start writing."}
        </div>
      {/if}
    </main>

    {#if showInspector && active && !sceneHidden}
      <aside class="side">
        <div class="tabs">
          <button aria-pressed={sideTab === "details"} title={shortcutText("Ctrl+Alt+I")} onclick={() => (sideTab = "details")}>Details</button>
          <button aria-pressed={sideTab === "review"} title={shortcutText("Ctrl+Alt+R")} onclick={() => (sideTab = "review")}>Review</button>
          <button class="close" title="Close" aria-label="Close panel" onclick={() => (showInspector = false)}>✕</button>
        </div>
        {#key active.scene.id}
          {#if sideTab === "details"}
            <SceneInspector
              scene={active.scene}
              chapterTitle={active.chapter.title}
              words={counts[active.scene.file] ?? 0}
              {povs}
              {tags}
              targets={linkTargets}
              linked={linkedNotes(links, linkTargets, active.scene.file)}
              backlinks={backlinksTo(links, linkTargets, active.scene.file)}
              onOpenLink={openMatch}
              onOpenNote={(file) => showNote(file)}
              onUpdate={(patch) => updateScene(active.scene.id, patch)}
            />
          {:else}
            <ReviewPanel
              config={aiConfig}
              file={active.scene.file}
              title={active.scene.title}
              words={counts[active.scene.file] ?? 0}
              ready={reviews !== null}
              text={reviewedText}
              review={reviews?.scenes[active.scene.file] ?? null}
              {running}
              error={reviewsError || (reviewFailure?.file === active.scene.file ? reviewFailure.error : "")}
              dismissed={reviews?.dismissed ?? []}
              onReview={reviewScene}
              onCancel={cancelReview}
              onShow={showQuote}
              onDismiss={dismissFinding}
              onSetUp={() => (showAiSettings = true)}
            />
          {/if}
        {/key}
      </aside>
    {/if}

    <footer class="status">
      <span class="scene-name">
        {#if notice}
          <span class="notice">{notice}</span>
        {:else if plan === "notes"}
          Notes
        {:else if plan === "statistics"}
          Statistics
        {:else if active}
          {active.chapter.title} › {active.scene.title}
        {/if}
      </span>
      {#if active && !sceneHidden}
        <span>{(counts[active.scene.file] ?? 0).toLocaleString()} words</span>
      {/if}
      {#if historyError}
        <span class="history-error" title={`Writing history is not being saved: ${historyError}`}>history ⚠</span>
      {/if}
      {#if backupError}
        <button class="toggle history-error" title={`The last backup failed: ${backupError}`} onclick={() => (showBackups = true)}>
          backup ⚠
        </button>
      {/if}
      <span class="goal-anchor">
        <button class="goal-toggle" onclick={() => (showGoals = !showGoals)} aria-label="Goals and writing history">
          {@render stat("session", sessionWords, manifest.sessionGoal, true)}
          {@render stat("today", todayWords, manifest.dailyGoal, true)}
          {@render stat("total", total, manifest.wordGoal, false)}
        </button>
        {#if showGoals}
          <GoalPopover
            goals={{ wordGoal: manifest.wordGoal, dailyGoal: manifest.dailyGoal, sessionGoal: manifest.sessionGoal }}
            weekWords={sumLastDays(history, 7)}
            streak={manifest.dailyGoal ? streak(history, manifest.dailyGoal) : null}
            onSave={setGoals}
            onClose={() => (showGoals = false)}
          />
        {/if}
      </span>
      <button
        class={["toggle", { on: typewriter }]}
        aria-pressed={typewriter}
        title={shortcutText("Typewriter mode: keep the cursor line centred (Ctrl+Shift+T)")}
        onclick={() => {
          typewriter = !typewriter;
          focusEditor();
        }}
      >
        typewriter
      </button>
      <button
        class={["toggle", { on: focusMode }]}
        aria-pressed={focusMode}
        title={shortcutText(`Focus mode: dim all but the current ${manifest.settings.focusUnit} (Ctrl+Shift+F)`)}
        onclick={() => {
          focusMode = !focusMode;
          focusEditor();
        }}
      >
        focus
      </button>
      {#if !sceneHidden}
        <button
          class={["toggle", { on: showInspector && sideTab === "details" }]}
          title={shortcutText("Scene details (Ctrl+Alt+I)")}
          onclick={() => toggleSide("details")}
        >
          details
        </button>
        <button
          class={["toggle", { on: showInspector && sideTab === "review" }]}
          title={shortcutText("AI review of the scene (Ctrl+Alt+R)")}
          onclick={() => toggleSide("review")}
        >
          {running ? "reviewing…" : "review"}
        </button>
      {/if}
      {#if active && !sceneHidden}
        <button
          class={["toggle", { on: snapshotText !== null }]}
          title={`Scene snapshots (${keysOf("snapshots")})`}
          onclick={toggleSnapshots}
        >
          snapshots
        </button>
      {/if}
      <span class={["save", shownSave.status]} title={shownSave.hint}><span class="dot">●</span> {shownSave.label}</span>
    </footer>
  </div>
  {#if snapshotText !== null && active}
    <SnapshotDialog
      {root}
      file={active.scene.file}
      sceneTitle={active.scene.title}
      current={snapshotText}
      revision={snapshotRevision}
      onRestore={restoreText}
      onClose={() => {
        snapshotText = null;
        focusEditor();
      }}
    />
  {/if}
  {#if showTrash}
    <TrashDialog
      {root}
      sceneTitles={Object.fromEntries(allScenes.map((s) => [s.file, s.title]))}
      onRestore={restoreFromTrash}
      onClose={() => {
        showTrash = false;
        focusEditor();
      }}
    />
  {/if}
  {#if showBackups}
    <BackupDialog
      {root}
      config={manifest.backup}
      running={backupsRunning > 0}
      error={backupError}
      status={backupStatus}
      revision={backupRevision}
      onChooseFolder={chooseBackupFolder}
      onTurnOff={() => setBackup({ folder: "" })}
      onSetInterval={(intervalMinutes) => setBackup({ intervalMinutes })}
      onBackUp={backUp}
      onRestore={restoreInPlace}
      onRestoreCopy={(backup) => restoreCopy(backup.path)}
      onClose={() => {
        showBackups = false;
        focusEditor();
      }}
    />
  {/if}
  {#if showExport}
    <ExportDialog
      chapters={manifest.chapters}
      {counts}
      options={manifest.export}
      busy={exporting}
      result={exportResult}
      error={exportError}
      onUpdate={updateExport}
      onExport={exportManuscript}
      onClose={() => {
        showExport = false;
        focusEditor();
      }}
    />
  {/if}
  {#if showAiSettings}
    <AiDialog config={aiConfig} onSave={(config) => (aiConfig = config)} onClose={() => (showAiSettings = false)} />
  {/if}
  {#if showSettings}
    <SettingsDialog
      settings={manifest.settings}
      {spell}
      {dictionary}
      onUpdate={updateSettings}
      onDictionaryChange={setDictionary}
      onClose={() => (showSettings = false)}
    />
  {/if}
{:else}
  <div class="welcome">
    <h1>Talcum</h1>
    <p>Choose a folder to open an existing project, or an empty folder to start a new one.</p>
    <div class="welcome-actions">
      <button onclick={chooseProject}>Open project folder…</button>
      <button onclick={chooseImport}>Import markdown file…</button>
      <button onclick={chooseImportFolder}>Import markdown folder…</button>
    </div>
    {#if inMenu === false}
      <button onclick={toggleMenuEntry}>{menuEntryLabel}</button>
    {/if}
    <p class="hint">Press <kbd>F1</kbd> for keyboard shortcuts.</p>
  </div>
{/if}

{#if showShortcuts}
  <ShortcutsDialog onClose={() => (showShortcuts = false)} />
{/if}

{#if importing}
  <ImportDialog
    source={importing.source}
    preview={importing.preview}
    busy={importBusy}
    onSplit={(split) => importing && previewImport(importing.source, split)}
    onImport={runImport}
    onCancel={() => (importing = null)}
  />
{/if}

<style>
  .app {
    display: grid;
    grid-template-rows: 1fr auto;
    height: 100vh;
  }

  main {
    position: relative;
    min-height: 0;
    min-width: 0;
    --tabs-height: 0px;
  }

  main.tabbed {
    --tabs-height: 36px;
  }

  .tab-strip {
    position: absolute;
    z-index: 1; /* over the notes view, which leaves room for it */
    inset: 0 0 auto;
    height: var(--tabs-height);
  }

  .tab-strip.beside-list {
    left: 260px;
  }

  .side {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    background: var(--bg-panel);
    border-left: 1px solid var(--border);
  }

  .tabs {
    display: flex;
    gap: 0.9rem;
    padding: 0.5rem 0.9rem 0;
    font-size: 0.8rem;
    color: var(--fg-muted);
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    padding: 0.2rem 0 0.4rem;
    border-bottom: 2px solid transparent;
  }

  .tabs button:hover {
    color: var(--fg);
  }

  .tabs button[aria-pressed="true"] {
    color: var(--fg);
    border-bottom-color: var(--accent);
  }

  .tabs .close {
    margin-left: auto;
  }

  .editor-host {
    height: 100%;
    padding-top: var(--tabs-height);
  }

  .editor-host.covered {
    visibility: hidden;
  }

  .next-scene {
    margin-top: 2.5rem;
    padding: 0.2rem 0;
    font-family: var(--font-ui);
    font-size: 0.8rem;
    color: var(--fg-muted);
    opacity: 0.7;
    user-select: none;
  }

  .next-scene:hover,
  .next-scene:focus-visible {
    color: var(--accent);
    opacity: 1;
  }

  .empty-msg {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--fg-muted);
  }

  .status {
    grid-column: 1 / -1;
    display: flex;
    gap: 1.25rem;
    align-items: center;
    padding: 0.3rem 0.9rem;
    font-size: 0.75rem;
    color: var(--fg-muted);
    border-top: 1px solid var(--border);
    background: var(--bg-panel);
    font-variant-numeric: tabular-nums;
  }

  .scene-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status > :not(.goal-anchor),
  .stat {
    white-space: nowrap;
  }

  .goal-anchor {
    position: relative;
  }

  .goal-toggle {
    display: flex;
    gap: 1.25rem;
    align-items: baseline;
    padding: 0.1rem 0.3rem 0.25rem;
    border-radius: 3px;
    font-variant-numeric: tabular-nums;
  }

  .goal-toggle:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .stat {
    position: relative;
  }

  .stat .bar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: -0.2rem;
    height: 2px;
    border-radius: 1px;
    background: linear-gradient(
      to right,
      var(--accent) calc(var(--progress) * 100%),
      var(--border) calc(var(--progress) * 100%)
    );
  }

  .stat .bar.done {
    background: #6a9a5b;
  }

  .toggle {
    padding: 0.1rem 0.3rem;
    border-radius: 3px;
  }

  .toggle:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 6%, transparent);
  }

  .toggle.on {
    color: var(--accent);
  }

  .notice {
    color: var(--accent);
  }

  .history-error {
    color: #c0392b;
  }

  /* Wide enough for every label, so the bar doesn't shift while typing. */
  .save {
    min-width: 4.6rem;
  }

  .save.saved .dot {
    color: #6a9a5b;
  }
  .save.saving .dot {
    color: #c9a227;
  }
  .save.error {
    color: #c0392b;
  }

  .welcome {
    height: 100vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    font-family: var(--font-prose);
  }

  .welcome h1 {
    font-size: 2.5rem;
    font-weight: 400;
    margin: 0;
  }

  .welcome p {
    color: var(--fg-muted);
  }

  .welcome .hint {
    margin-top: 1.5rem;
    font-family: var(--font-ui);
    font-size: 0.8rem;
  }

  .welcome kbd {
    padding: 0.05rem 0.35rem;
    border: 1px solid var(--border);
    border-bottom-width: 2px;
    border-radius: 4px;
    font: inherit;
  }

  .welcome-actions {
    display: flex;
    gap: 0.6rem;
  }

  .welcome button {
    margin-top: 1rem;
    padding: 0.6rem 1.2rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg-panel);
    font-family: var(--font-ui);
  }

  .welcome button:hover {
    border-color: var(--accent);
  }
</style>
