<script module lang="ts">
  /** What an edit did, beyond the new text. */
  export interface EditInfo {
    /** Words in the text the edit replaced or deleted (approximate at the edges). */
    removedWords: number;
    /** The scene's text before the edit. */
    before: () => string;
  }
</script>

<script lang="ts">
  import { onDestroy, onMount, type Snippet } from "svelte";
  import { Annotation, Compartment, EditorState, Prec, type Extension, type StateEffect } from "@codemirror/state";
  import { EditorView, drawSelection, keymap, placeholder } from "@codemirror/view";
  import { defaultKeymap, history, historyKeymap, isolateHistory } from "@codemirror/commands";
  import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
  import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
  import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
  import { tags as t } from "@lezer/highlight";
  import { focusMode, type FocusUnit } from "./focusMode.ts";
  import type { LinkTarget } from "./links.ts";
  import { livePreview } from "./livePreview.ts";
  import { pageParts } from "./pageParts.ts";
  import { wikiLinks } from "./wikiLinks.ts";
  import { countWords } from "./wordcount.ts";

  let {
    onChange,
    typewriter = false,
    focusUnit = null,
    preview = true,
    links,
    onOpenLink,
    above,
    below,
  }: {
    onChange: (text: string, info: EditInfo) => void;
    typewriter?: boolean;
    /** Focus mode's unit, or null when focus mode is off. */
    focusUnit?: FocusUnit | null;
    /** Live preview: hide markdown syntax away from the cursor line. */
    preview?: boolean;
    /** What `[[links]]` can point to. */
    links: LinkTarget[];
    onOpenLink: (target: string) => void;
    /** Shown before and after the text, scrolling with it; both or neither. */
    above?: Snippet;
    below?: Snippet;
  } = $props();

  let host: HTMLDivElement;
  let aboveHost: HTMLDivElement;
  let belowHost: HTMLDivElement;
  /** Places `above` and `below`; made once they exist. */
  let parts: Extension = [];
  let view: EditorView | undefined;
  let currentKey: string | null = null;
  // Per-scene editor state, so undo history and cursor survive switching scenes.
  const states = new Map<string, EditorState>();
  /** Where each scene was scrolled to when last left. */
  const scrolls = new Map<string, StateEffect<unknown>>();
  /** Marks transactions that load a version from disk, so they aren't reported as edits. */
  const external = Annotation.define<boolean>();
  const typewriterMode = new Compartment();
  const focusCompartment = new Compartment();
  const previewCompartment = new Compartment();
  const linkCompartment = new Compartment();
  const partsCompartment = new Compartment();

  const proseHighlight = HighlightStyle.define([
    { tag: t.heading1, fontSize: "1.6em", fontWeight: "700" },
    { tag: t.heading2, fontSize: "1.35em", fontWeight: "700" },
    { tag: t.heading3, fontSize: "1.15em", fontWeight: "700" },
    { tag: [t.heading4, t.heading5, t.heading6], fontWeight: "700" },
    { tag: t.emphasis, fontStyle: "italic" },
    { tag: t.strong, fontWeight: "700" },
    { tag: t.strikethrough, textDecoration: "line-through" },
    { tag: t.link, color: "var(--accent)" },
    { tag: t.url, color: "var(--fg-muted)" },
    { tag: t.quote, fontStyle: "italic", color: "var(--fg-muted)" },
    { tag: t.monospace, fontFamily: "var(--font-mono)", fontSize: "0.9em" },
    { tag: [t.processingInstruction, t.meta, t.contentSeparator], color: "var(--fg-muted)" },
  ]);

  const theme = EditorView.theme({
    "&": { height: "100%", backgroundColor: "var(--bg)", color: "var(--fg)" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "var(--font-prose)", lineHeight: "1.75", overflow: "auto" },
    ".cm-content": {
      fontSize: "var(--editor-font-size)",
      maxWidth: "var(--editor-line-width)",
      margin: "0 auto",
      padding: "4rem 2rem 30vh",
      caretColor: "var(--accent)",
    },
    ".cm-line": { padding: "0" },
    ".cm-cursor": { borderLeftColor: "var(--accent)", borderLeftWidth: "2px" },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": {
      backgroundColor: "var(--selection) !important",
    },
    ".cm-placeholder": { color: "var(--fg-muted)", fontStyle: "italic" },
    ".cm-panels": { backgroundColor: "var(--bg-panel)", color: "var(--fg)", fontFamily: "var(--font-ui)" },
    ".cm-panels-top": { borderBottom: "1px solid var(--border)" },
    ".cm-searchMatch": { backgroundColor: "var(--selection)" },
    // CodeMirror's own panel controls assume a light theme unless told otherwise;
    // follow Talcum's theme variables instead. Scoped under the search panel to
    // outrank CodeMirror's light/dark base rules.
    ".cm-panel.cm-search .cm-textfield": {
      backgroundColor: "var(--bg)",
      color: "var(--fg)",
      border: "1px solid var(--border)",
      borderRadius: "3px",
      "&:focus": { outline: "none", borderColor: "var(--accent)" },
    },
    ".cm-panel.cm-search .cm-button": {
      backgroundImage: "none",
      backgroundColor: "var(--bg)",
      color: "var(--fg)",
      border: "1px solid var(--border)",
      borderRadius: "3px",
      "&:hover": { borderColor: "var(--accent)" },
      "&:active": { backgroundImage: "none", backgroundColor: "var(--selection)" },
    },
    ".cm-panel.cm-search label": { color: "var(--fg-muted)" },
    ".cm-panel.cm-search input[type=checkbox]": { accentColor: "var(--accent)" },
    ".cm-panel.cm-search [name=close]": { color: "var(--fg-muted)", cursor: "pointer" },
  });

  // Keeps the cursor line vertically centred, like a typewriter.
  const typewriterExt = [
    EditorState.transactionExtender.of((tr) =>
      tr.selection || tr.docChanged
        ? { effects: EditorView.scrollIntoView(tr.newSelection.main.head, { y: "center" }) }
        : null,
    ),
    // Over the padding in `theme`.
    Prec.high(EditorView.theme({ ".cm-content": { paddingTop: "50vh", paddingBottom: "50vh" } })),
  ];

  function extensions() {
    return [
      history(),
      drawSelection(),
      search({ top: true }),
      highlightSelectionMatches(),
      keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap]),
      markdown({ base: markdownLanguage }),
      syntaxHighlighting(proseHighlight),
      EditorView.lineWrapping,
      // Ask the webview for native spellcheck (WebKitGTK support varies; test this).
      EditorView.contentAttributes.of({
        spellcheck: "true",
        autocorrect: "on",
        autocapitalize: "sentences",
      }),
      placeholder("Begin…"),
      theme,
      typewriterMode.of(typewriter ? typewriterExt : []),
      focusCompartment.of(focusUnit ? focusMode(focusUnit) : []),
      previewCompartment.of(preview ? livePreview() : []),
      linkCompartment.of(wikiLinks(links, preview, onOpenLink)),
      partsCompartment.of(above && below ? parts : []),
      EditorView.updateListener.of((u) => {
        if (u.docChanged && !u.transactions.some((tr) => tr.annotation(external))) {
          let removedWords = 0;
          for (const tr of u.transactions) {
            tr.changes.iterChanges((fromA, toA) => {
              if (toA > fromA) removedWords += countWords(tr.startState.sliceDoc(fromA, toA));
            });
          }
          const start = u.startState;
          onChange(u.state.doc.toString(), { removedWords, before: () => start.doc.toString() });
        }
      }),
    ];
  }

  /** Shows the given scene. If `text` isn't what it had when last shown, that becomes an undoable change. */
  export function load(key: string, text: string, focus = true) {
    if (!view) return;
    if (currentKey) {
      states.set(currentKey, view.state);
      scrolls.set(currentKey, view.scrollSnapshot());
    }
    currentKey = key;
    let state = states.get(key);
    if (!state) {
      state = EditorState.create({ doc: text, extensions: extensions() });
    }
    view.setState(state);
    // The cached state may predate a mode or setting change.
    view.dispatch({ effects: modeEffects() });
    replace(key, text);
    const scroll = scrolls.get(key);
    if (scroll) view.dispatch({ effects: scroll });
    else view.scrollDOM.scrollTop = 0;
    if (typewriter) view.dispatch({ effects: EditorView.scrollIntoView(view.state.selection.main.head, { y: "center" }) });
    if (focus) view.focus();
  }

  /**
   * Replaces a scene's text with a version from disk. For the open scene this
   * is one undoable change (not reported via `onChange`); other scenes just
   * drop their cached state so they reload next time.
   */
  export function replace(key: string, text: string) {
    if (key !== currentKey || !view) {
      states.delete(key);
      scrolls.delete(key);
      return;
    }
    text = text.replace(/\r\n?/g, "\n"); // as the editor stores it, so the cursor fits
    if (text === view.state.doc.toString()) return;
    const head = Math.min(view.state.selection.main.head, text.length);
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: text },
      selection: { anchor: head },
      annotations: external.of(true),
    });
  }

  /** Replaces the open scene's text as one undoable edit, reported via `onChange` like typing. */
  export function restore(key: string, text: string) {
    if (key !== currentKey || !view) return;
    const head = Math.min(view.state.selection.main.head, text.length);
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: text },
      selection: { anchor: head },
      userEvent: "restore",
      annotations: isolateHistory.of("full"),
    });
  }

  /** The open scene's current text. */
  export function text() {
    return view?.state.doc.toString() ?? "";
  }

  /** The selected text, if it is within one line. */
  export function selectedLineText() {
    const range = view?.state.selection.main;
    const text = range ? view!.state.sliceDoc(range.from, range.to) : "";
    return text.includes("\n") ? "" : text;
  }

  /** Selects `length` characters at a line (from 1) and column, scrolled to the middle. */
  export function reveal(line: number, column: number, length: number) {
    if (!view) return;
    const { doc } = view.state;
    const start = doc.line(Math.min(line, doc.lines));
    const from = Math.min(start.from + column, start.to);
    select(from, Math.min(from + length, start.to));
  }

  /** Selects a range of the open scene, scrolled to the middle. */
  export function select(from: number, to: number) {
    if (!view) return;
    view.dispatch({
      selection: { anchor: from, head: to },
      effects: EditorView.scrollIntoView(from, { y: "center" }),
    });
    view.focus();
  }

  /** Carries a scene's or note's state over to a new key, e.g. after a file is renamed. */
  export function rekey(from: string, to: string) {
    const state = states.get(from);
    states.delete(from);
    if (state) states.set(to, state);
    const scroll = scrolls.get(from);
    scrolls.delete(from);
    if (scroll) scrolls.set(to, scroll);
    if (currentKey === from) currentKey = to;
  }

  /** Drops cached state, e.g. after a scene is deleted. */
  export function forget(key: string) {
    states.delete(key);
    scrolls.delete(key);
    if (key === currentKey) currentKey = null;
  }

  /** Drops every cached state, e.g. when a project is loaded: a restored copy reuses scene ids. */
  export function reset() {
    states.clear();
    scrolls.clear();
    currentKey = null;
  }

  export function focus() {
    view?.focus();
  }

  /** Re-measures layout, e.g. after the font or text size changes. */
  export function refresh() {
    view?.requestMeasure();
  }

  function modeEffects() {
    return [
      typewriterMode.reconfigure(typewriter ? typewriterExt : []),
      focusCompartment.reconfigure(focusUnit ? focusMode(focusUnit) : []),
      previewCompartment.reconfigure(preview ? livePreview() : []),
      linkCompartment.reconfigure(wikiLinks(links, preview, onOpenLink)),
      partsCompartment.reconfigure(above && below ? parts : []),
    ];
  }

  $effect(() => {
    // Build the effects first: this reads the props even before the view
    // exists, so the effect is subscribed to them from its first run.
    const effects = modeEffects();
    view?.dispatch({ effects });
  });

  onMount(() => {
    parts = pageParts(aboveHost, belowHost);
    view = new EditorView({ parent: host, state: EditorState.create({ extensions: extensions() }) });
  });

  onDestroy(() => view?.destroy());
</script>

<div class="editor" bind:this={host}></div>
<!-- CodeMirror moves these two into the page while they are shown. -->
<div hidden>
  <div bind:this={aboveHost}>{@render above?.()}</div>
  <div bind:this={belowHost}>{@render below?.()}</div>
</div>

<style>
  .editor {
    height: 100%;
    min-height: 0;
  }
</style>
