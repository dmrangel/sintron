// Temas: cada um é uma classe em themes/*.css que define os valores de base dos tokens --app-*.
import { ref } from "vue";

export const THEMES = [
  { id: "modrinth-dark", label: "Escuro" },
  { id: "modrinth-oled", label: "OLED" },
  { id: "modrinth-light", label: "Claro" },
] as const;
export type ThemeId = (typeof THEMES)[number]["id"];

export const theme = ref<ThemeId>("modrinth-dark");

export function setTheme(id: ThemeId) {
  const root = document.documentElement.classList;
  for (const t of THEMES) root.toggle(`theme-${t.id}`, t.id === id);
  theme.value = id;
  localStorage.setItem("theme", id);
}
export function initTheme() {
  const saved = localStorage.getItem("theme");
  setTheme(THEMES.find((t) => t.id === saved)?.id ?? "modrinth-dark");
}
