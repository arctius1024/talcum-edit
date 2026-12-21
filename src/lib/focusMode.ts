import { RangeSetBuilder, type EditorState, type Text } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";

export const FOCUS_UNITS = ["paragraph", "sentence"] as const;
export type FocusUnit = (typeof FOCUS_UNITS)[number];

type Range = { from: number; to: number };

/** The run of non-blank lines around `pos` (just the line itself if it is blank). */
export function paragraphAt(doc: Text, pos: number): Range {
  const line = doc.lineAt(pos);
  if (!line.text.trim()) return { from: line.from, to: line.to };
  let first = line;
  let last = line;
  while (first.number > 1) {
    const prev = doc.line(first.number - 1);
    if (!prev.text.trim()) break;
    first = prev;
  }
  while (last.number < doc.lines) {
    const next = doc.line(last.number + 1);
    if (!next.text.trim()) break;
    last = next;
  }
  return { from: first.from, to: last.to };
}

// Terminal punctuation, optional closing quotes/brackets, then whitespace.
const SENTENCE_END = /[.!?…]+["'”’»)\]]*\s+/gu;

/**
 * The sentence containing `offset` within `text`, as offsets into `text`,
 * excluding the whitespace that follows it. Abbreviations ("Mr.") split
 * sentences; that's accepted for a visual aid.
 */
export function sentenceAt(text: string, offset: number): Range {
  let from = 0;
  let to = text.length;
  for (const m of text.matchAll(SENTENCE_END)) {
    const boundary = m.index + m[0].length;
    if (boundary <= offset) {
      from = boundary;
    } else {
      to = m.index + m[0].trimEnd().length;
      break;
    }
  }
  return { from, to };
}

function unitAt(doc: Text, pos: number, unit: FocusUnit): Range {
  const para = paragraphAt(doc, pos);
  if (unit === "paragraph") return para;
  const s = sentenceAt(doc.sliceString(para.from, para.to), pos - para.from);
  return { from: para.from + s.from, to: para.from + s.to };
}

/** The undimmed range: the unit(s) spanned by the main selection. */
function activeRange(state: EditorState, unit: FocusUnit): Range {
  const { anchor, head } = state.selection.main;
  const a = unitAt(state.doc, anchor, unit);
  const b = anchor === head ? a : unitAt(state.doc, head, unit);
  return { from: Math.min(a.from, b.from), to: Math.max(a.to, b.to) };
}

const dimmed = Decoration.mark({ class: "cm-dimmed" });

function build(view: EditorView, unit: FocusUnit): DecorationSet {
  const active = activeRange(view.state, unit);
  const builder = new RangeSetBuilder<Decoration>();
  for (const { from, to } of view.visibleRanges) {
    if (from < Math.min(to, active.from)) builder.add(from, Math.min(to, active.from), dimmed);
    if (Math.max(from, active.to) < to) builder.add(Math.max(from, active.to), to, dimmed);
  }
  return builder.finish();
}

/** Dims all text outside the paragraph or sentence holding the cursor. */
export function focusMode(unit: FocusUnit) {
  return [
    ViewPlugin.fromClass(
      class {
        decorations: DecorationSet;
        constructor(view: EditorView) {
          this.decorations = build(view, unit);
        }
        update(u: ViewUpdate) {
          if (u.docChanged || u.selectionSet || u.viewportChanged) this.decorations = build(u.view, unit);
        }
      },
      { decorations: (p) => p.decorations },
    ),
    EditorView.baseTheme({ ".cm-dimmed": { opacity: "0.3" } }),
  ];
}
