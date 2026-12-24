import type { Chapter, Scene } from "./api.ts";

export const EXPORT_FORMATS = [
  { value: "docx", label: "Word (DOCX)", name: "Word document", extension: "docx" },
  { value: "pdf", label: "PDF", name: "PDF", extension: "pdf" },
  { value: "epub", label: "E-book (EPUB)", name: "E-book", extension: "epub" },
  { value: "markdown", label: "Single markdown file", name: "Markdown", extension: "md" },
];

export const SCENE_BREAKS = [
  { value: "#", label: "#" },
  { value: "* * *", label: "* * *" },
  { value: "", label: "Blank line" },
];

export const LINE_BREAKS = [
  { value: "break", label: "Keep as line breaks" },
  { value: "paragraph", label: "Start a new paragraph" },
  { value: "join", label: "Join into one line" },
];

/** The scenes an export includes, in order. */
export function includedScenes(chapters: Chapter[], excluded: string[]): Scene[] {
  const out = new Set(excluded);
  return chapters.filter((c) => !out.has(c.id)).flatMap((c) => c.scenes.filter((s) => !out.has(s.id)));
}

/** A file name to suggest for a project title, without its extension. */
export function exportName(title: string): string {
  return title.replace(/[\\/:*?"<>|\p{Cc}]+/gu, " ").replace(/\s+/g, " ").trim().replace(/^\.+/, "") || "Manuscript";
}
