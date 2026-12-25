import type { Settings } from "./api.ts";
import { FOCUS_UNITS, type FocusUnit } from "./focusMode.ts";

export const THEMES = ["system", "light", "dark", "sepia"] as const;
export type Theme = (typeof THEMES)[number];

/** Font presets; any other `font` value is treated as a font family name. */
export const FONT_PRESETS: Record<string, { label: string; stack: string }> = {
  serif: { label: "Serif", stack: `"iA Writer Quattro S", "Literata", "Source Serif 4", Georgia, serif` },
  sans: { label: "Sans", stack: `"Inter", "Source Sans 3", Cantarell, system-ui, sans-serif` },
  mono: { label: "Mono", stack: `"iA Writer Mono S", "JetBrains Mono", "Fira Code", monospace` },
};

export const FONT_SIZE = { min: 12, max: 32 };
export const LINE_WIDTH = { min: 25, max: 80 };

export const DEFAULT_SETTINGS: Settings = {
  theme: "system",
  font: "serif",
  fontSize: 19,
  lineWidth: 40,
  focusUnit: "paragraph",
  livePreview: true,
  sceneHeading: true,
  language: "",
};

/** Matches the Rust side's accepted dictionary names (they become file names). */
const LANGUAGE = /^[A-Za-z0-9_-]{1,32}$/;

const clamp = (n: number, { min, max }: { min: number; max: number }, fallback: number) =>
  Number.isFinite(n) ? Math.min(Math.max(Math.round(n), min), max) : fallback;

/** Fills gaps and pulls out-of-range values (e.g. from a hand-edited manifest) back into range. */
export function normalize(s: Partial<Settings> | null | undefined): Settings {
  const d = DEFAULT_SETTINGS;
  return {
    theme: THEMES.includes(s?.theme as Theme) ? s!.theme! : d.theme,
    font: s?.font?.trim() || d.font,
    fontSize: clamp(s?.fontSize ?? d.fontSize, FONT_SIZE, d.fontSize),
    lineWidth: clamp(s?.lineWidth ?? d.lineWidth, LINE_WIDTH, d.lineWidth),
    focusUnit: FOCUS_UNITS.includes(s?.focusUnit as FocusUnit) ? s!.focusUnit! : d.focusUnit,
    livePreview: typeof s?.livePreview === "boolean" ? s.livePreview : d.livePreview,
    sceneHeading: typeof s?.sceneHeading === "boolean" ? s.sceneHeading : d.sceneHeading,
    language: LANGUAGE.test(s?.language?.trim() ?? "") ? s!.language!.trim() : d.language,
  };
}

function fontStack(font: string): string {
  const preset = FONT_PRESETS[font];
  if (preset) return preset.stack;
  return `"${font.replace(/["\\]/g, "")}", ${FONT_PRESETS.serif.stack}`;
}

const darkQuery = () => window.matchMedia("(prefers-color-scheme: dark)");

/** Applies settings to the document; `null` restores the defaults (e.g. on the welcome screen). */
export function applySettings(settings: Settings | null) {
  const s = normalize(settings);
  const root = document.documentElement;
  const theme = s.theme === "system" ? (darkQuery().matches ? "dark" : "light") : s.theme;
  root.dataset.theme = theme;
  root.style.setProperty("--font-prose", fontStack(s.font));
  root.style.setProperty("--editor-font-size", `${s.fontSize}px`);
  root.style.setProperty("--editor-line-width", `${s.lineWidth}em`);
}

/** Calls `fn` when the OS light/dark preference changes; returns an unsubscribe function. */
export function onSystemThemeChange(fn: () => void): () => void {
  const query = darkQuery();
  query.addEventListener("change", fn);
  return () => query.removeEventListener("change", fn);
}
