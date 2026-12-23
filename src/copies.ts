// Última versão de cada tela, guardada para quando a cota do Spotify acaba. Só nomes, links e capas (URL).
import { ref } from "vue";

const PREFIX = "copy:";
const MAX_AGE = 7 * 24 * 3_600_000;
/** O localStorage aceita ~5 milhões de caracteres, e a lista de curtidas também mora lá. */
const MAX_CHARS = 3_000_000;

interface Copy {
  at: number;
  value: unknown;
}
const keys = () => Object.keys(localStorage).filter((k) => k.startsWith(PREFIX));
function read(k: string): Copy | null {
  try {
    return JSON.parse(localStorage.getItem(k) ?? "null");
  } catch {
    return null;
  }
}

/** Tira as cópias vencidas e, se faltar espaço, as mais antigas. */
function makeRoom(needed: number) {
  const all = keys()
    .map((k) => ({ k, at: read(k)?.at ?? 0, size: localStorage.getItem(k)!.length }))
    .sort((a, b) => a.at - b.at);
  let total = all.reduce((n, c) => n + c.size, needed);
  for (const c of all) {
    if (total <= MAX_CHARS && Date.now() - c.at < MAX_AGE) return;
    localStorage.removeItem(c.k);
    total -= c.size;
  }
}
export function saveCopy(key: string, value: unknown) {
  const text = JSON.stringify({ at: Date.now(), value });
  try {
    makeRoom(text.length);
    localStorage.setItem(PREFIX + key, text);
  } catch {
    // Sem espaço: esta tela fica sem cópia.
  }
}
export function clearCopies() {
  keys().forEach((k) => localStorage.removeItem(k));
}
/** Descurtiu ou removeu da biblioteca: some também das listas guardadas. */
export function removeFromCopies(uris: string[]) {
  for (const k of keys().filter((k) => /^copy:(liked|albums|playlists):/.test(k))) {
    const c = read(k) as { at: number; value: { items: { uri: string }[]; total: number } } | null;
    const items = c?.value.items.filter((i) => !uris.includes(i.uri));
    if (!c || !items || items.length === c.value.items.length) continue;
    const total = c.value.total - (c.value.items.length - items.length);
    localStorage.setItem(k, JSON.stringify({ at: c.at, value: { ...c.value, items, total } }));
  }
}

/** A tela aberta está mostrando uma cópia: de quando ela é e por quê. */
export const copyNotice = ref<{ at: number; why: string } | null>(null);

/** A cópia, se o erro for a pausa pedida pelo Spotify (textos de pause_text, em spotify.rs); senão, repassa o erro. */
export function copyInstead<T>(key: string, error: unknown, quiet: boolean): T {
  const why = String(error);
  const c = /cota do Spotify|pediu uma pausa/.test(why) ? read(PREFIX + key) : null;
  if (!c || Date.now() - c.at > MAX_AGE) throw error;
  if (!quiet) copyNotice.value = { at: Math.min(c.at, copyNotice.value?.at ?? Infinity), why };
  return c.value as T;
}
