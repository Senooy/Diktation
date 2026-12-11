export interface ShortcutsConfig {
  dictate_global: string;
  quick_search: string;
  new_note: string;
  settings: string;
  toggle_sidebar: string;
  toggle_recording: string;
}

export const DEFAULT_SHORTCUTS: ShortcutsConfig = {
  dictate_global: "Alt+Space",
  quick_search: "Mod+K",
  new_note: "Mod+N",
  settings: "Mod+,",
  toggle_sidebar: "Mod+\\",
  toggle_recording: "Mod+Shift+R",
};

const MODIFIER_KEYS = new Set([
  "Control",
  "Shift",
  "Alt",
  "Meta",
  "AltGraph",
  "OS",
]);

function normalizeKeyName(e: KeyboardEvent): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;
  if (e.code === "Space" || e.key === " ") return "Space";
  if (/^F([1-9]|1[0-2])$/.test(e.key)) return e.key;
  if (e.code.startsWith("Key") && e.code.length === 4) {
    return e.code.slice(3).toUpperCase();
  }
  if (e.code.startsWith("Digit") && e.code.length === 6) {
    return e.code.slice(5);
  }
  const special: Record<string, string> = {
    Comma: ",",
    Period: ".",
    Slash: "/",
    Backslash: "\\",
    Semicolon: ";",
    BracketLeft: "[",
    BracketRight: "]",
    Minus: "-",
    Equal: "=",
    Enter: "Enter",
    Tab: "Tab",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
  };
  if (special[e.code]) return special[e.code];
  if (e.key.length === 1) return e.key.toUpperCase();
  return null;
}

/**
 * Convertit un KeyboardEvent en chaîne canonique (ex. `Mod+K`, `Alt+Space`, `F8`).
 * Renvoie `null` si l'utilisateur n'a appuyé que sur des modificateurs.
 */
export function captureKeyboardEvent(
  e: KeyboardEvent,
  isMac: boolean
): string | null {
  const key = normalizeKeyName(e);
  if (!key) return null;

  const isFnKey = /^F([1-9]|1[0-2])$/.test(key);
  const parts: string[] = [];

  if (isMac) {
    if (e.metaKey) parts.push("Mod");
    if (e.ctrlKey) parts.push("Ctrl");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
  } else {
    if (e.ctrlKey) parts.push("Mod");
    if (e.metaKey) parts.push("Super");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
  }

  // Exige au moins un modificateur sauf pour les touches de fonction F1–F12.
  if (parts.length === 0 && !isFnKey) return null;

  parts.push(key);
  return parts.join("+");
}

export function matchesShortcut(
  e: KeyboardEvent,
  shortcut: string | undefined,
  isMac: boolean
): boolean {
  if (!shortcut || !shortcut.trim()) return false;
  const key = normalizeKeyName(e);
  if (!key) return false;

  const tokens = shortcut.split("+").map((t) => t.trim());
  const targetKey = tokens[tokens.length - 1];
  if (!targetKey || targetKey.toLowerCase() !== key.toLowerCase()) return false;

  const mods = new Set(tokens.slice(0, -1).map((m) => m.toLowerCase()));
  const wantMod = mods.has("mod");
  const wantCtrl = mods.has("ctrl") || mods.has("control");
  const wantSuper = mods.has("super") || mods.has("meta") || mods.has("cmd");
  const wantAlt = mods.has("alt") || mods.has("option");
  const wantShift = mods.has("shift");

  if (isMac) {
    return (
      e.metaKey === (wantMod || wantSuper) &&
      e.ctrlKey === wantCtrl &&
      e.altKey === wantAlt &&
      e.shiftKey === wantShift
    );
  }
  return (
    e.ctrlKey === (wantMod || wantCtrl) &&
    e.metaKey === wantSuper &&
    e.altKey === wantAlt &&
    e.shiftKey === wantShift
  );
}

export function formatShortcut(
  shortcut: string | undefined,
  isMac: boolean
): string {
  if (!shortcut || !shortcut.trim()) return "Non défini";
  const tokens = shortcut.split("+").map((t) => t.trim());
  const mapped = tokens.map((t) => {
    const low = t.toLowerCase();
    if (low === "mod") return isMac ? "⌘" : "Ctrl";
    if (low === "ctrl" || low === "control") return isMac ? "⌃" : "Ctrl";
    if (low === "alt" || low === "option") return isMac ? "⌥" : "Alt";
    if (low === "shift") return isMac ? "⇧" : "Shift";
    if (low === "super" || low === "meta") return isMac ? "⌘" : "Super";
    if (low === "space") return "Espace";
    return t;
  });
  return isMac ? mapped.join(" ") : mapped.join(" + ");
}

/** Génère la ligne `o.bind(...)` pour Hyprland / Omarchy (`~/.config/hypr/bindings.lua`). */
export function toHyprlandBind(shortcut: string | undefined): string {
  const sc = shortcut?.trim() || "Alt+Space";
  const tokens = sc.split("+").map((t) => t.trim()).filter(Boolean);
  const combo = tokens
    .map((t) => {
      const low = t.toLowerCase();
      if (low === "mod" || low === "ctrl" || low === "control") return "CTRL";
      if (low === "alt" || low === "option") return "ALT";
      if (low === "shift") return "SHIFT";
      if (low === "super" || low === "meta") return "SUPER";
      if (low === "space") return "SPACE";
      return t.toUpperCase();
    })
    .join(" + ");
  return `o.bind("${combo}", "Diktation", "diktation --toggle")`;
}
