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
  areLiked: (uris: string[]) => invoke<boolean[]>("lib_are_liked", { uris }),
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
  if (!prefix) likes.clear();
}

// ---- Curtidas ----
/** Curtidas conhecidas, por URI, comuns às listas e à barra do player. Ausente = ainda não sabemos. */
export const likes = reactive(new Map<string, boolean>());
const asking = new Set<string>();
let wanted: string[] = [];
const isTrack = (uri: string) => uri.startsWith("spotify:track:");

/** Descobre se as faixas estão curtidas, juntando os pedidos em lotes de 40 (limite do Spotify). */
export function checkLikes(uris: string[], again = false) {
  for (const u of uris) {
    if (!isTrack(u) || asking.has(u) || (!again && likes.has(u))) continue;
    asking.add(u);
    if (wanted.push(u) === 1) setTimeout(flushLikes, 50);
  }
}
async function flushLikes() {
  const all = wanted;
  wanted = [];
  for (let i = 0; i < all.length; i += 40) {
    const part = all.slice(i, i + 40);
    const before = part.map((u) => likes.get(u));
    try {
      const r = await lib.areLiked(part);
      // Se o usuário clicou no coração durante a consulta, vale o clique.
      part.forEach((u, n) => likes.get(u) === before[n] && likes.set(u, r[n]));
    } catch {
      // Sem permissão ou cota: sem coração. Não insiste nos lotes seguintes; tenta ao reabrir a lista.
      all.slice(i).forEach((u) => asking.delete(u));
      return;
    }
    part.forEach((u) => asking.delete(u));
  }
}

const saving = new Set<string>();
/** Curte ou descurte: o coração muda na hora e volta atrás se o Spotify recusar. */
export async function toggleLike(uri: string) {
  const was = likes.get(uri);
  if (was === undefined || saving.has(uri)) return;
  saving.add(uri);
  likes.set(uri, !was);
  if (await attempt(() => lib.setLiked(uri, !was), was ? "Removida das curtidas" : "Adicionada às curtidas")) forget("liked");
  else likes.set(uri, was);
  saving.delete(uri);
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
