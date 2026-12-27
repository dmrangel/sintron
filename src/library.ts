// Navegação e biblioteca (espelha src-tauri/src/library.rs).
import { invoke } from "@tauri-apps/api/core";
import { computed, reactive, ref, shallowReactive, watch } from "vue";
import { report } from "./report";
import { clearCopies, copyInstead, copyNotice, removeFromCopies, saveCopy } from "./copies";
import { search } from "./pages/searchState";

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
  owner?: string | null;
  playable: boolean;
}
export interface Page {
  items: Item[];
  total: number;
  next: number | null;
  /** O próprio álbum. */
  info?: Item;
}
export type SearchKind = "track" | "artist" | "album" | "playlist";
export type SearchResult = Record<"tracks" | "artists" | "albums" | "playlists", Page>;

export interface Profile {
  id: string;
  name: string;
  image: string | null;
}

export const lib = {
  profile: () => invoke<Profile>("lib_profile"),
  search: (q: string, kinds: string, offset = 0) => invoke<SearchResult>("lib_search", { q, kinds, offset }),
  playlists: (offset: number) => invoke<Page>("lib_playlists", { offset }),
  liked: (offset: number) => invoke<Page>("lib_liked", { offset }),
  albums: (offset: number) => invoke<Page>("lib_albums", { offset }),
  playlistItems: (id: string, offset: number) => invoke<Page>("lib_playlist_items", { id, offset }),
  album: (id: string, offset: number) => invoke<{ info: Item; page: Page }>("lib_album", { id, offset }),
  artist: (id: string) => invoke<Item>("lib_artist", { id }),
  artistAlbums: (id: string, offset: number) => invoke<Page>("lib_artist_albums", { id, offset }),
  artistSongs: (id: string, offset: number) => invoke<Page>("lib_artist_songs", { id, offset }),
  recent: () => invoke<Page>("lib_recent"),
  top: (kind: "tracks" | "artists") => invoke<Page>("lib_top", { kind }),
  queue: () => invoke<{ current: Item | null; next: Item[] }>("lib_queue"),
  areLiked: (uris: string[]) => invoke<boolean[]>("lib_are_liked", { uris }),
  setLiked: (uris: string[], liked: boolean) => invoke<void>("lib_set_liked", { uris, liked }),
  playContext: (context: string, start?: string, positionMs?: number) =>
    invoke<void>("play_context", { context, start: start ?? null, positionMs: positionMs && Math.round(positionMs) }),
  playTracks: (uris: string[], positionMs = 0) => invoke<void>("play_tracks", { uris, positionMs: Math.round(positionMs) }),
  queueAdd: (uri: string) => invoke<void>("queue_add", { uri }),
  setShuffle: (on: boolean) => invoke<void>("set_shuffle", { on }),
  setRepeat: (mode: "off" | "context" | "track") => invoke<void>("set_repeat", { mode }),
};

// Cache curto em memória: voltar para uma tela não gasta a cota do Spotify de novo.
const cache = new Map<string, { at: number; value: Promise<unknown> }>();
/** `copy`: sem cota, mostra a última versão guardada ("show" avisa na tela, "quiet" não, "no" devolve o erro). */
export function cached<T>(key: string, load: () => Promise<T>, ttlMs = 5 * 60_000, copy: "show" | "quiet" | "no" = "show"): Promise<T> {
  const hit = cache.get(key);
  let value = hit?.value as Promise<T>;
  if (!hit || Date.now() - hit.at >= ttlMs) {
    const mine = session;
    value = load();
    cache.set(key, { at: Date.now(), value });
    value.then(
      // A busca muda a cada letra: não vale guardar. Se saiu da conta no meio, também não.
      (v) => mine === session && !key.startsWith("search:") && saveCopy(key, v),
      () => cache.delete(key),
    );
  }
  return copy === "no" ? value : value.catch((e) => copyInstead<T>(key, e, copy === "quiet"));
}
export function forget(prefix = "") {
  for (const k of cache.keys()) if (k.startsWith(prefix)) cache.delete(k);
  if (!prefix) {
    likes.clear();
    versions.clear();
    localStorage.removeItem(LIKED);
    clearCopies();
    Object.assign(search, { q: "", tab: "track", result: null });
    copyNotice.value = null;
    indexedAt = null;
    session++;
  }
}

// ---- Curtidas ----
/** O que está na biblioteca (músicas curtidas, álbuns e playlists salvos), por URI, comuns às listas e à barra do player. Ausente = ainda não sabemos. */
export const likes = reactive(new Map<string, boolean>());
/** Consultas em andamento. */
const asking = shallowReactive(new Set<string>());
let wanted: string[] = [];
const isTrack = (uri: string) => uri.startsWith("spotify:track:");
const isSavable = (uri: string) => /^spotify:(track|album|playlist):/.test(uri);

// O Spotify tem mais de um URI para a mesma música (relançamento, single e álbum, troca por país) e toca um
// diferente do que está na lista. O campo que ligava os dois (linked_from) saiu da API em fev/2026, então
// a mesma música é a de mesmo título, mesmos artistas e duração igual (até 2 s).
export interface Song {
  uri: string;
  name: string;
  artists: string;
  ms: number;
}
export const songOf = (i: Item): Song => ({ uri: i.uri, name: i.name, artists: i.subtitle, ms: i.duration_ms ?? 0 });
const songKey = (s: Song) => `${s.name}|${s.artists}`.toLowerCase();
const sameLength = (a: number, b: number) => a > 0 && b > 0 && Math.abs(a - b) <= 2000;
export const sameSong = (a: Song, b: Song) => a.uri === b.uri || (songKey(a) === songKey(b) && sameLength(a.ms, b.ms));

/** URIs já vistos de cada música, com a duração. */
const versions = shallowReactive(new Map<string, Map<string, number>>());
function remember(s: Song) {
  if (!isTrack(s.uri)) return;
  const k = songKey(s);
  const known = versions.get(k);
  if (!known) versions.set(k, shallowReactive(new Map([[s.uri, s.ms]])));
  else if (known.get(s.uri) !== s.ms) known.set(s.uri, s.ms);
}
const likedVersions = (s: Song) =>
  [...(versions.get(songKey(s)) ?? [])].filter(([u, ms]) => likes.get(u) && (u === s.uri || sameLength(ms, s.ms))).map(([u]) => u);
/** Curtida em qualquer versão? undefined = ainda não sabemos. */
export function isLiked(s: Song): boolean | undefined {
  return likes.get(s.uri) || likedVersions(s).length > 0 || likes.get(s.uri);
}

/** Mostra o coração? Só some durante a consulta: se ela falhar (cota), ainda dá para curtir. */
export const canLike = (s: Song) => isLiked(s) !== undefined || (isSavable(s.uri) && !asking.has(s.uri));

/** Músicas da própria lista de curtidas. */
export function markLiked(songs: Song[]) {
  for (const s of songs) {
    remember(s);
    if (isTrack(s.uri)) likes.set(s.uri, true);
  }
}

// A lista de curtidas mostra que outra versão da música foi curtida. Ler tudo custa um pedido a cada 50
// músicas, então ela fica guardada e, ao abrir o app, a primeira página basta para saber o que mudou.
const LIKED = "liked-index";
interface LikedIndex {
  total: number;
  /** Mais recentes primeiro, como no Spotify. */
  songs: Song[];
}
function readIndex(): LikedIndex | null {
  try {
    return JSON.parse(localStorage.getItem(LIKED) ?? "null");
  } catch {
    return null;
  }
}
function saveIndex(x: LikedIndex) {
  try {
    localStorage.setItem(LIKED, JSON.stringify(x));
  } catch {
    // Sem espaço: na próxima vez lê tudo de novo.
  }
}
/** As curtidas já guardadas no computador, sem gastar a cota. Vazia até a primeira leitura terminar. */
export const likedSongs = (): Song[] => (readIndex()?.songs ?? []).filter((s) => likes.get(s.uri) !== false);
/** A lista guardada com as novidades da primeira página, ou null se algo mais mudou e é preciso ler tudo. */
function catchUp(old: LikedIndex | null, p: Page): LikedIndex | null {
  const first = old?.songs[0]?.uri;
  const added = p.items.findIndex((i) => i.uri === first);
  if (!old || added < 0 || p.total !== old.total + added) return null;
  if (!p.items.slice(added).every((i, n) => i.uri === old.songs[n]?.uri)) return null;
  return { total: p.total, songs: [...p.items.slice(0, added).map(songOf), ...old.songs] };
}
/** Curtiu ou descurtiu aqui: a lista guardada acompanha. */
function editIndex(s: Song, uris: string[], liked: boolean) {
  const x = readIndex();
  if (!x || !isTrack(s.uri)) return;
  const songs = x.songs.filter((o) => !uris.includes(o.uri));
  const total = x.total - (x.songs.length - songs.length);
  saveIndex(liked ? { total: total + 1, songs: [s, ...songs] } : { total, songs });
}

let indexedAt: number | null = null;
let session = 0;
async function indexLiked() {
  if (indexedAt !== null && Date.now() - indexedAt < 60_000) return;
  indexedAt = Infinity;
  const mine = session;
  const know = (songs: Song[]) => {
    for (const s of songs) {
      remember(s);
      // Se o usuário descurtiu durante a leitura, vale o clique.
      if (isTrack(s.uri) && !likes.has(s.uri)) likes.set(s.uri, true);
    }
  };
  try {
    let p = await cached("liked:0", () => lib.liked(0), undefined, "no");
    if (mine !== session) return;
    const known = catchUp(readIndex(), p);
    const songs = known?.songs ?? p.items.map(songOf);
    know(songs);
    // Leitura completa sem pressa: abrir e fechar o app logo em seguida não gasta a cota.
    for (let n = 1; !known && p.next !== null && n < 200; n++) {
      await new Promise((r) => setTimeout(r, n === 1 ? 60_000 : 1500));
      if (mine !== session) return;
      const at: number = p.next;
      p = await cached(`liked:${at}`, () => lib.liked(at), undefined, "no");
      if (mine !== session) return;
      const more = p.items.map(songOf);
      know(more);
      songs.push(...more);
    }
    const kept = songs.filter((s) => likes.get(s.uri) !== false);
    saveIndex({ total: p.total - (songs.length - kept.length), songs: kept });
  } catch {
    // Cota ou rede: tenta de novo na próxima lista aberta, depois de 1 min.
    if (mine !== session) return;
    indexedAt = Date.now();
    know(readIndex()?.songs ?? []);
  }
}

/** Descobre se as faixas estão curtidas, juntando os pedidos em lotes de 40 (limite do Spotify). */
export function checkLikes(songs: Song[], again = false) {
  for (const s of songs) {
    remember(s);
    const u = s.uri;
    if (!isSavable(u) || asking.has(u) || (!again && likes.has(u))) continue;
    asking.add(u);
    if (wanted.push(u) === 1) setTimeout(flushLikes, 50);
  }
  if (songs.some((s) => isTrack(s.uri))) indexLiked();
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
      // Sem permissão ou cota: coração vazio, que ainda curte. Não insiste nos lotes seguintes; tenta ao reabrir a lista.
      all.slice(i).forEach((u) => asking.delete(u));
      return;
    }
    part.forEach((u) => asking.delete(u));
  }
}

const saving = new Set<string>();
/** Curte ou descurte (todas as versões): o coração muda na hora e volta atrás se o Spotify recusar. */
export async function toggleLike(s: Song) {
  const was = isLiked(s);
  const key = songKey(s);
  if (!canLike(s) || saving.has(key)) return;
  // Remover uma playlist própria a apaga: sem o perfil não dá para saber de quem ela é.
  if (was && s.uri.includes(":playlist:") && !profile.value) {
    await attempt(() => Promise.reject("o Spotify ainda não informou seu perfil; tente remover esta playlist mais tarde"));
    return;
  }
  saving.add(key);
  const uris = was ? [...new Set([s.uri, ...likedVersions(s)])].slice(0, 40) : [s.uri];
  const before = uris.map((u) => likes.get(u));
  uris.forEach((u) => likes.set(u, !was));
  const where = isTrack(s.uri) ? "das curtidas|às curtidas" : "da biblioteca|à biblioteca";
  const text = was ? `Removido ${where.split("|")[0]}` : `Adicionado ${where.split("|")[1]}`;
  if (await attempt(() => lib.setLiked(uris, !was), text)) {
    forget(isTrack(s.uri) ? "liked" : s.uri.includes(":album:") ? "albums" : "playlists");
    editIndex(s, uris, !was);
    if (was) removeFromCopies(uris);
  } else uris.forEach((u, n) => (before[n] === undefined ? likes.delete(u) : likes.set(u, before[n])));
  saving.delete(key);
}

// ---- Perfil ----
export const profile = ref<Profile | null>(null);
export async function loadProfile() {
  try {
    profile.value = await cached("profile", lib.profile, undefined, "quiet");
  } catch {
    // Sem nome e foto o menu continua funcionando.
  }
}
/** Álbuns e playlists de outras pessoas. Remover uma playlist própria seria apagá-la: essas ficam de fora
 * (sem o perfil não sabemos quais são: o coração aparece, mas toggleLike não remove). */
export const canSave = (i: Item) => i.kind === "album" || (i.kind === "playlist" && !!i.owner && i.owner !== profile.value?.id);

// ---- Rotas ----
/** Telas com lista de faixas. */
export type CollectionRoute = { name: "liked" } | { name: "playlist"; item: Item } | { name: "album"; id: string };
export type Route =
  | { name: "home" | "search" | "playlists" | "albums" | "queue" | "eq" | "settings" }
  | { name: "artist"; id: string }
  | { name: "artist-songs"; id: string; artist: string }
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
  if (error) report(`aviso: ${text}`);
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

/** Lista paginada: carrega a primeira página e as seguintes sob demanda, sem misturar respostas antigas.
 * `removed`: quantas das já lidas saíram da lista no Spotify (descurtidas): as seguintes subiram esse tanto. */
export function usePaged(key: string, load: (offset: number) => Promise<Page>, ttlMs?: number, removed?: (items: Item[]) => number) {
  const s = reactive({ items: [] as Item[], total: 0, next: 0 as number | null, loading: false, error: "", info: undefined as Item | undefined });
  let running: Promise<void> | null = null;
  let counted = 0;
  const more = () => (s.next === null ? Promise.resolve() : (running ??= read(s.next)));
  async function read(next: number) {
    // Junto de `loading`: quem reage a ele já pode pedir a página seguinte.
    const done = () => ((running = null), (s.loading = false));
    s.loading = true;
    s.error = "";
    const out = removed?.(s.items) ?? 0;
    const offset = Math.max(0, next - (out - counted));
    try {
      const p = await cached(`${key}:${offset}`, () => load(offset), ttlMs);
      s.items.push(...p.items);
      s.total = p.total;
      s.info = p.info ?? s.info;
      s.next = p.next;
      counted = out;
    } catch (e) {
      s.error = String(e);
    } finally {
      done();
    }
  }
  /** Lê até haver 100 músicas a partir desta (o máximo que o Spotify aceita de uma vez), em no máximo 2 páginas:
   * cada uma gasta a cota. Se falhar, toca o que já tem. */
  async function fill(from?: Item) {
    const enough = () => s.items.slice(Math.max(0, from ? s.items.indexOf(from) : 0)).filter((i) => i.playable).length >= 100;
    for (let n = 0; n < 2 && !enough() && s.next !== null; n++) {
      await more();
      if (s.error) break;
    }
  }
  more();
  return { s, more, fill };
}

// ---- Músicas do artista ----
/** Tira as repetidas (single e álbum), mantendo a primeira de cada. */
export function unique(items: Item[]): Item[] {
  const seen = new Map<string, Song[]>();
  return items.filter((i) => {
    const s = songOf(i);
    const same = seen.get(songKey(s)) ?? [];
    if (same.some((x) => sameSong(x, s))) return false;
    seen.set(songKey(s), [...same, s]);
    return true;
  });
}
/** Mais conhecidas: a consulta própria saiu da API em fev/2026; a busca pelo artista traz as mais relevantes antes. */
export async function artistTop(a: Item): Promise<Item[]> {
  const r = await lib.search(`artist:"${a.name.replace(/"/g, "")}"`, "track");
  // A busca é por nome: tira os homônimos.
  return unique(r.tracks.items.filter((t) => t.artists.some((x) => x.id === a.id))).slice(0, 5);
}
/** As páginas podem vir sem nada novo e a tela pede a seguinte sozinha: a pausa poupa a cota do Spotify. */
export async function artistSongs(id: string, offset: number): Promise<Page> {
  if (offset) await new Promise((r) => setTimeout(r, 400));
  return lib.artistSongs(id, offset);
}

const plain = (t: string) => t.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
/** Todas as palavras aparecem no nome, artista ou álbum (sem ligar para acento e maiúscula)? */
export function matches(i: Item, q: string) {
  const text = plain(`${i.name} ${i.subtitle} ${i.album?.name ?? ""}`);
  return plain(q).split(/\s+/).every((w) => text.includes(w));
}
/** Busca dentro de uma lista paginada: enquanto houver texto, carrega o que falta para procurar em tudo. */
export function useFilter(s: { items: Item[]; next: number | null; loading: boolean; error: string }, more: () => void) {
  const q = ref("");
  const active = computed(() => !!q.value.trim());
  const items = computed(() => (active.value ? s.items.filter((i) => matches(i, q.value.trim())) : s.items));
  watch([active, () => s.loading], (_, __, stop) => {
    if (!active.value || s.loading || s.next === null || s.error) return;
    const t = setTimeout(more, 150);
    stop(() => clearTimeout(t));
  });
  return { q, active, items };
}
