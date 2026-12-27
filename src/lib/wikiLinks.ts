import { autocompletion, type Completion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { syntaxTree } from "@codemirror/language";
import { Prec, type EditorState, type Range } from "@codemirror/state";
import { Decoration, EditorView, keymap, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import { modKey, shortcutText } from "./platform.ts";
import { activeLines, hidden } from "./livePreview.ts";
import { LINK, linkTo, resolveLink, type LinkTarget } from "./links.ts";

const HINT = shortcutText("Ctrl+click or Ctrl+Enter to open");
const linked = Decoration.mark({ class: "cm-wikilink", attributes: { title: HINT } });
const missing = Decoration.mark({
  class: "cm-wikilink cm-wikilink-missing",
  attributes: { title: `Nothing has this title yet. ${HINT.replace("open", "create a note")}` },
});

const inCode = (state: EditorState, pos: number) => /Code/.test(syntaxTree(state).resolveInner(pos, 1).name);

function build(view: EditorView, targets: LinkTarget[], preview: boolean): DecorationSet {
  const { state } = view;
  const active = activeLines(view);
  const decos: Range<Decoration>[] = [];
  for (const { from, to } of view.visibleRanges) {
    for (const m of state.sliceDoc(from, to).matchAll(LINK)) {
      const start = from + m.index;
      const end = start + m[0].length;
      if (inCode(state, start)) continue;
      decos.push((resolveLink(targets, m[1]) ? linked : missing).range(start, end));
      if (preview && !active.has(state.doc.lineAt(start).number)) {
        // Show only the link's text, or its target if it has none.
        const text = m[3] && m[3].length > 1 ? end - 2 - (m[3].length - 1) : start + 2;
        decos.push(hidden.range(start, text), hidden.range(end - 2, end));
      }
    }
  }
  return Decoration.set(decos, true);
}

/** The target of the link around `pos`, if any. */
function linkAt(state: EditorState, pos: number): string | null {
  const line = state.doc.lineAt(pos);
  for (const m of line.text.matchAll(LINK)) {
    const start = line.from + m.index;
    if (pos >= start && pos <= start + m[0].length) return inCode(state, start) ? null : m[1].trim();
  }
  return null;
}

/** Inserts a link's target, closing the brackets unless they are already there. */
function insert(target: string) {
  return (view: EditorView, _: Completion, from: number, to: number) => {
    const closed = view.state.sliceDoc(to, to + 2) === "]]";
    view.dispatch({
      changes: { from, to, insert: closed ? target : `${target}]]` },
      selection: { anchor: from + target.length + 2 },
      userEvent: "input.complete",
    });
  };
}

function complete(targets: LinkTarget[]) {
  return (context: CompletionContext): CompletionResult | null => {
    const typed = context.matchBefore(/\[\[[^\[\]|#]*$/);
    if (!typed) return null;
    const options = targets.flatMap((t): Completion[] => {
      const target = linkTo(targets, t);
      if (!target) return [];
      // A longer target needed to tell equal titles apart shouldn't show in the text.
      const text = target === t.title ? target : `${target}|${t.title}`;
      return [{ label: t.title, detail: t.group, boost: t.kind === "note" ? 1 : 0, apply: insert(text) }];
    });
    return { from: typed.from + 2, options, validFor: /^[^\[\]|#]*$/ };
  };
}

/**
 * `[[wiki-links]]`: highlighting, completion after `[[`, and opening with
 * Ctrl+click or Ctrl+Enter. With `preview`, brackets are hidden off the cursor line.
 */
export function wikiLinks(targets: LinkTarget[], preview: boolean, onOpen: (target: string) => void) {
  return [
    ViewPlugin.fromClass(
      class {
        decorations: DecorationSet;
        constructor(view: EditorView) {
          this.decorations = build(view, targets, preview);
        }
        update(u: ViewUpdate) {
          if (
            u.docChanged ||
            u.selectionSet ||
            u.viewportChanged ||
            u.focusChanged ||
            syntaxTree(u.startState) !== syntaxTree(u.state)
          ) {
            this.decorations = build(u.view, targets, preview);
          }
        }
      },
      { decorations: (p) => p.decorations },
    ),
    autocompletion({ override: [complete(targets)], icons: false }),
    EditorView.domEventHandlers({
      mousedown(e, view) {
        if (e.button !== 0 || !modKey(e)) return false;
        if (!(e.target as Element).closest?.(".cm-wikilink")) return false;
        const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
        const target = pos === null ? null : linkAt(view.state, pos);
        if (target === null) return false;
        e.preventDefault();
        onOpen(target);
        return true;
      },
    }),
    Prec.high(
      keymap.of([
        {
          key: "Mod-Enter",
          run: (view) => {
            const target = linkAt(view.state, view.state.selection.main.head);
            if (target === null) return false;
            onOpen(target);
            return true;
          },
        },
      ]),
    ),
    EditorView.theme({
      ".cm-wikilink": { color: "var(--accent)" },
      ".cm-wikilink-missing": { opacity: "0.7", textDecoration: "underline dotted" },
      ".cm-tooltip": {
        backgroundColor: "var(--bg)",
        color: "var(--fg)",
        border: "1px solid var(--border)",
        borderRadius: "5px",
      },
      ".cm-tooltip.cm-tooltip-autocomplete > ul": { fontFamily: "var(--font-ui)", fontSize: "0.85rem" },
      ".cm-tooltip.cm-tooltip-autocomplete > ul > li": { padding: "0.25rem 0.5rem" },
      ".cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]": {
        backgroundColor: "var(--selection)",
        color: "var(--fg)",
      },
      ".cm-completionDetail": { color: "var(--fg-muted)", fontStyle: "normal" },
    }),
  ];
}
