// Bandeja, atalhos globais e abrir com o Windows (espelha src-tauri/src/desktop.rs).
import { invoke } from "@tauri-apps/api/core";
import { ref } from "vue";

export interface DesktopSettings {
  quit_on_close: boolean;
  autostart: boolean;
  shortcuts: { enabled: boolean; keys: Record<string, string> };
  /** Atalhos que o Windows recusou, por ação. */
  errors: Record<string, string>;
}

export const desktop = {
  get: () => invoke<DesktopSettings>("desktop_get"),
  set: (settings: DesktopSettings) => invoke<DesktopSettings>("desktop_set", { settings }),
  recording: (on: boolean) => invoke<void>("desktop_recording", { on }),
};

/** Ação cujo atalho está sendo gravado: enquanto isso, as teclas do app não valem. */
export const recording = ref<string | null>(null);

export const ACTIONS: [id: string, label: string][] = [
  ["toggle", "Tocar ou pausar"],
  ["next", "Próxima"],
  ["previous", "Anterior"],
  ["volume_up", "Aumentar o volume"],
  ["volume_down", "Diminuir o volume"],
  ["show", "Abrir o Sintron"],
];

/** "Ctrl+Alt+KeyS" a partir da tecla; null enquanto só houver Ctrl, Alt… ou se faltar um deles. */
export function shortcutOf(e: KeyboardEvent): string | null {
  if (/^(Control|Alt|Shift|Meta|OS)(Left|Right)$/.test(e.code) || !e.code) return null;
  if (!e.ctrlKey && !e.altKey && !e.metaKey) return null;
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super", e.code].filter(Boolean).join("+");
}

const NAMES: Record<string, string> = { Super: "Win", Space: "Espaço", ArrowLeft: "←", ArrowRight: "→", ArrowUp: "↑", ArrowDown: "↓" };
export const shortcutLabel = (keys: string) => keys.split("+").map((k) => NAMES[k] ?? k.replace(/^(Key|Digit)/, "")).join(" + ");
