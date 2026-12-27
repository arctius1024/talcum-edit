/** What differs between macOS and the other systems in the interface. */

export const IS_MAC = typeof navigator !== "undefined" && navigator.platform.startsWith("Mac");

/**
 * Whether the key for shortcuts is held: Cmd on macOS, where Ctrl moves the cursor, else Ctrl.
 * Not AltGr, which Windows can report as Ctrl+Alt: it types letters such as ś and ó.
 */
export function modKey(e: KeyboardEvent | MouseEvent) {
  return IS_MAC ? e.metaKey && !e.ctrlKey : (e.ctrlKey || e.metaKey) && !e.getModifierState("AltGraph");
}

const SYMBOLS: Record<string, string> = { Ctrl: "⌘", Alt: "⌥", Shift: "⇧", Tab: "⇥", Enter: "↩" };
/** The order macOS shows them in. */
const ORDER = ["Alt", "Shift", "Ctrl"];

/**
 * Writes shortcuts in `text` as the system does: `Ctrl+Alt+S` becomes `⌥⌘S` on
 * macOS. Tabs are switched with the real Ctrl key there too.
 */
export function shortcutText(text: string, mac = IS_MAC) {
  if (!mac) return text;
  return text.replace(/((?:(?:Ctrl|Alt|Shift)\+)+)([^\s)]+)/g, (_, held: string, key: string) => {
    const keys = held.split("+").filter(Boolean);
    const symbols = ORDER.filter((k) => keys.includes(k)).map((k) => SYMBOLS[k]);
    if (key === "Tab" && keys.includes("Ctrl")) symbols.unshift("⌃", ...symbols.splice(0).filter((s) => s !== "⌘"));
    return symbols.join("") + (SYMBOLS[key] ?? key);
  });
}
