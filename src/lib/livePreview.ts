import { syntaxTree } from "@codemirror/language";
import type { Range } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from "@codemirror/view";

export const hidden = Decoration.replace({});

class RuleWidget extends WidgetType {
  toDOM() {
    const rule = document.createElement("span");
    rule.className = "cm-rule";
    return rule;
  }
  eq() {
    return true;
  }
  // Let clicks through, so clicking the rule puts the cursor on its line.
  ignoreEvent() {
    return false;
  }
}

const rule = Decoration.replace({ widget: new RuleWidget() });
const quoteLine = Decoration.line({ class: "cm-quote-line" });

/** Line numbers touched by the selection, or none when the editor is unfocused. */
export function activeLines(view: EditorView): Set<number> {
  const lines = new Set<number>();
  if (!view.hasFocus) return lines;
  const { doc } = view.state;
  for (const r of view.state.selection.ranges) {
    const last = doc.lineAt(r.to).number;
    for (let n = doc.lineAt(r.from).number; n <= last; n++) lines.add(n);
  }
  return lines;
}

function build(view: EditorView): DecorationSet {
  const { state } = view;
  const { doc } = state;
  const active = activeLines(view);
  const decos: Range<Decoration>[] = [];
  // A node spanning two visible ranges is visited twice; record each decoration once.
  const seen = new Set<string>();

  const hide = (from: number, to: number, deco = hidden) => {
    const key = `${from}:${to}`;
    if (from < to && !seen.has(key) && !active.has(doc.lineAt(from).number)) {
      seen.add(key);
      decos.push(deco.range(from, to));
    }
  };
  /** End of a marker, including one following space if present. */
  const withSpace = (to: number) => (doc.sliceString(to, to + 1) === " " ? to + 1 : to);

  for (const { from, to } of view.visibleRanges) {
    syntaxTree(state).iterate({
      from,
      to,
      enter: (node) => {
        switch (node.name) {
          case "HeaderMark":
            // Setext underlines (=== / ---) sit on their own line; hiding them would leave a blank one.
            if (node.node.parent?.name.startsWith("ATXHeading")) hide(node.from, withSpace(node.to));
            break;
          case "EmphasisMark":
          case "StrikethroughMark":
            hide(node.from, node.to);
            break;
          case "CodeMark":
            if (node.node.parent?.name === "InlineCode") hide(node.from, node.to);
            break;
          case "QuoteMark":
            hide(node.from, withSpace(node.to));
            break;
          case "HorizontalRule":
            hide(node.from, node.to, rule);
            break;
          case "Blockquote":
            for (let pos = node.from; pos <= node.to; ) {
              const line = doc.lineAt(pos);
              const key = `q${line.from}`;
              if (!seen.has(key)) {
                seen.add(key);
                decos.push(quoteLine.range(line.from));
              }
              pos = line.to + 1;
            }
            break;
          case "Link": {
            // Inline links only: show the text of [text](url "title").
            const marks = node.node.getChildren("LinkMark");
            if (node.node.getChild("URL") && marks.length >= 2 && doc.sliceString(marks[0].from, marks[0].to) === "[") {
              hide(marks[0].from, marks[0].to);
              hide(marks[1].from, node.to);
            }
            break;
          }
        }
      },
    });
  }
  return Decoration.set(decos, true);
}

/**
 * Obsidian-style live preview: hides markdown syntax (heading and emphasis
 * markers, inline code ticks, quote markers, link URLs) and draws `---` as a
 * rule, except on the lines holding the selection.
 */
export function livePreview() {
  return [
    ViewPlugin.fromClass(
      class {
        decorations: DecorationSet;
        constructor(view: EditorView) {
          this.decorations = build(view);
        }
        update(u: ViewUpdate) {
          if (
            u.docChanged ||
            u.selectionSet ||
            u.viewportChanged ||
            u.focusChanged ||
            syntaxTree(u.startState) !== syntaxTree(u.state)
          ) {
            this.decorations = build(u.view);
          }
        }
      },
      { decorations: (p) => p.decorations },
    ),
    EditorView.theme({
      ".cm-line.cm-quote-line": { borderLeft: "3px solid var(--border)", paddingLeft: "0.9em" },
      ".cm-rule": {
        display: "inline-block",
        width: "100%",
        verticalAlign: "middle",
        borderTop: "1px solid var(--fg-muted)",
      },
    }),
  ];
}
