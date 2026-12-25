import { StateField, type EditorState } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";

/** Shows an element that belongs to someone else, e.g. one kept up to date by Svelte. */
class ElementWidget extends WidgetType {
  constructor(readonly element: HTMLElement) {
    super();
  }
  // A new wrapper each time: CodeMirror may drop an old one after making its replacement.
  toDOM() {
    const wrapper = document.createElement("div");
    wrapper.style.whiteSpace = "normal"; // the text around it keeps every space
    wrapper.append(this.element);
    return wrapper;
  }
  eq(other: ElementWidget) {
    return other.element === this.element;
  }
}

/**
 * Puts `above` before the text and `below` after it, scrolling along with it.
 * They are widgets, not part of the document. Create this once per editor and
 * reuse it, so that reconfiguring doesn't rebuild them.
 */
export function pageParts(above: HTMLElement, below: HTMLElement) {
  const top = Decoration.widget({ widget: new ElementWidget(above), block: true, side: -1 });
  const bottom = Decoration.widget({ widget: new ElementWidget(below), block: true, side: 1 });
  const build = (state: EditorState) => Decoration.set([top.range(0), bottom.range(state.doc.length)]);
  return [
    StateField.define<DecorationSet>({
      create: build,
      update: (parts, tr) => (tr.docChanged ? build(tr.state) : parts),
      provide: (field) => EditorView.decorations.from(field),
    }),
    // Going to the start of the text shows what is above it too.
    EditorView.scrollHandler.of((view, range, { y }) => {
      if (range.head !== 0 || y !== "nearest") return false;
      view.scrollDOM.scrollTop = 0;
      return true;
    }),
  ];
}
