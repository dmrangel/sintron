// Navegação e biblioteca (espelha src-tauri/src/library.rs).
import { invoke } from "@tauri-apps/api/core";
import { reactive, ref } from "vue";

export interface Ref {
  id: string;
  name: string;
}
export interface Item {
  kind: "track" | "episode" | "album" | "playlist" | "artist";
  id: string;
  uri: string;
  name: string;
  subtitle: string;
  image: string | null;
  duration_ms: number | null;
  artists: Ref[];
  album: Ref | null;
  playable: boolean;
}
export interface Page {
  items: Item[];
  total: number;
  next: number | null;
}
export type SearchKind = "track" | "artist" | "album" | "playlist";
export type SearchResult = Record<"tracks" | "artists" | "albums" | "playlists", Page>;

export const lib = {
  search: (q: string, kinds: string, offset = 0) => invoke<SearchResult>("lib_search", { q, kinds, offset }),
  playlists: (offset: number) => invoke<Page>("lib_playlists", { offset }),
  liked: (offset: number) => invoke<Page>("lib_liked", { offset }),
  albums: (offset: number) => invoke<Page>("lib_albums", { offset }),
  playlistItems: (id: string, offset: number) => invoke<Page>("lib_playlist_items", { id, offset }),
  album: (id: string, offset: number) => invoke<{ info: Item; page: Page }>("lib_album", { id, offset }),
  artist: (id: string) => invoke<Item>("lib_artist", { id }),
  artistAlbums: (id: string, offset: number) => invoke<Page>("lib_artist_albums", { id, offset }),
  recent: () => invoke<Page>("lib_recent"),
  top: (kind: "tracks" | "artists") => invoke<Page>("lib_top", { kind }),
  queue: () => invoke<{ current: Item | null; next: Item[] }>("lib_queue"),
  isLiked: (uri: string) => invoke<boolean>("lib_is_liked", { uri }),
  setLiked: (uri: string, liked: boolean) => invoke<void>("lib_set_liked", { uri, liked }),
  playContext: (context: string, start?: string) => invoke<void>("play_context", { context, start: start ?? null }),
  playTracks: (uris: string[]) => invoke<void>("play_tracks", { uris }),
  queueAdd: (uri: string) => invoke<void>("queue_add", { uri }),
  setShuffle: (on: boolean) => invoke<void>("set_shuffle", { on }),
  setRepeat: (mode: "off" | "context" | "track") => invoke<void>("set_repeat", { mode }),
};

// Cache curto em memória: voltar para uma tela não gasta a cota do Spotify de novo.
const cache = new Map<string, { at: number; value: Promise<unknown> }>();
export function cached<T>(key: string, load: () => Promise<T>, ttlMs = 5 * 60_000): Promise<T> {
  const hit = cache.get(key);
  if (hit && Date.now() - hit.at < ttlMs) return hit.value as Promise<T>;
  const value = load();
  cache.set(key, { at: Date.now(), value });
  value.catch(() => cache.delete(key));
  return value;
}
export function forget(prefix = "") {
  for (const k of cache.keys()) if (k.startsWith(prefix)) cache.delete(k);
}

// ---- Rotas ----
/** Telas com lista de faixas. */
export type CollectionRoute = { name: "liked" } | { name: "playlist"; item: Item } | { name: "album"; id: string };
export type Route =
  | { name: "home" | "search" | "playlists" | "albums" | "queue" | "eq" | "settings" }
  | { name: "artist"; id: string }
  | CollectionRoute;

export const nav = reactive<{ stack: Route[] }>({ stack: [{ name: "home" }] });
export const routeKey = (r: Route) => r.name + ("id" in r ? r.id : "item" in r ? r.item.id : "");

export function go(r: Route) {
  if (routeKey(r) !== routeKey(nav.stack[nav.stack.length - 1])) nav.stack = [...nav.stack.slice(-29), r];
}
export function back() {
  if (nav.stack.length > 1) nav.stack = nav.stack.slice(0, -1);
}
export function open(i: Item) {
  if (i.kind === "playlist") go({ name: "playlist", item: i });
  else if (i.kind === "album") go({ name: "album", id: i.id });
  else if (i.kind === "artist") go({ name: "artist", id: i.id });
}

// ---- Avisos ----
export const toast = ref<{ text: string; error: boolean } | null>(null);
let toastTimer = 0;
export function notify(text: string, error = false) {
  toast.value = { text, error };
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (toast.value = null), error ? 7000 : 2500);
}
/** Executa e mostra o erro como aviso. Devolve true se deu certo. */
export async function attempt(fn: () => Promise<unknown>, ok?: string): Promise<boolean> {
  try {
    await fn();
    if (ok) notify(ok);
    return true;
  } catch (e) {
    notify(String(e), true);
    return false;
  }
}

/** Lista paginada: carrega a primeira página e as seguintes sob demanda, sem misturar respostas antigas. */
export function usePaged(key: string, load: (offset: number) => Promise<Page>) {
  const s = reactive({ items: [] as Item[], total: 0, next: 0 as number | null, loading: false, error: "" });
  async function more() {
    if (s.loading || s.next === null) return;
    s.loading = true;
    s.error = "";
    const offset = s.next;
    try {
      const p = await cached(`${key}:${offset}`, () => load(offset));
      s.items.push(...p.items);
      s.total = p.total;
      s.next = p.next;
    } catch (e) {
      s.error = String(e);
    } finally {
      s.loading = false;
    }
  }
  more();
  return { s, more };
}
