// Aleatório inteligente: o do Spotify não é oferecido a outros apps (conferido em 26/12/2026), então a ordem é
// montada aqui. Espaça os artistas, deixa para o fim o que tocou há pouco e mistura curtidas dos mesmos artistas.
import { cached, lib, likedSongs, sameSong, songOf, unique, type Item, type Page, type Song } from "./library";
import { computed } from "vue";
import { api, currentSong, player, positionAt } from "./player";
import { LIKED_ORIGIN, playedFrom, setSource, smart, type Origin } from "./queue";

/** O Spotify aceita até 100 músicas por vez. */
const MAX = 100;
/** Páginas lidas por sorteio: numa lista enorme, ler tudo gastaria a cota. */
const PAGES = 5;
/** Uma curtida a cada 5 músicas. */
const MIX = 5;

type Random = () => number;
export function shuffled<T>(list: T[], random: Random = Math.random): T[] {
  const a = [...list];
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

/** Afasta as músicas do mesmo artista, mudando a ordem o mínimo. `before`: artistas que vêm logo antes. */
export function spread<T extends { artist: string }>(list: T[], before: string[] = []): T[] {
  const left = [...list];
  const count = new Map<string, number>();
  left.forEach((t) => count.set(t.artist, (count.get(t.artist) ?? 0) + 1));
  const out: T[] = [];
  const last = before.slice(-3);
  while (left.length) {
    // Um artista com metade do que falta tem de entrar agora, senão sobra repetido no fim.
    const [top, n] = [...count].reduce((a, b) => (b[1] > a[1] ? b : a));
    let at = n * 2 > left.length && last[last.length - 1] !== top ? left.findIndex((t) => t.artist === top) : -1;
    for (let gap = 3; at < 0 && gap > 0; gap--) {
      const near = last.slice(-gap);
      at = left.findIndex((t) => !near.includes(t.artist));
    }
    const [t] = left.splice(Math.max(0, at), 1);
    const rest = count.get(t.artist)! - 1;
    if (rest) count.set(t.artist, rest);
    else count.delete(t.artist);
    out.push(t);
    last.push(t.artist);
  }
  return out;
}

/** `recent`: mais recentes primeiro. `liked`: curtidas para misturar. `now`: a música que continua tocando, antes de todas. */
export function smartOrder(items: Item[], recent: Song[], liked: Song[], now: Song | null = null, random: Random = Math.random) {
  const list = unique(items.filter((t) => t.kind === "track" && t.playable && !(now && sameSong(now, songOf(t)))));
  const max = now ? MAX - 1 : MAX;
  const songs = list.map((t) => ({ ...songOf(t), artist: (t.artists[0]?.name ?? t.subtitle).toLowerCase() }));
  const playedAt = (s: Song) => recent.findIndex((r) => sameSong(r, s));

  // Só curtidas de artistas que já estão na lista: uma qualquer quebraria o clima dela.
  const artists = [...new Set(songs.map((s) => s.artist))];
  const guests = shuffled(liked, random).flatMap((s) => {
    const names = s.artists.toLowerCase();
    const artist = artists.find((a) => a && (names === a || names.startsWith(`${a}, `)));
    return artist && s.uri.startsWith("spotify:track:") && playedAt(s) < 0 && !(now && sameSong(now, s)) && !songs.some((x) => sameSong(x, s)) ? [{ ...s, artist }] : [];
  });
  const extra = guests.slice(0, Math.floor(Math.min(songs.length, max) / MIX));

  const fresh = shuffled(songs.filter((s) => playedAt(s) < 0), random).slice(0, max - extra.length);
  const singing = now?.artists.toLowerCase();
  const before = artists.filter((a) => a && (singing === a || singing?.startsWith(`${a}, `)));
  const first = spread(shuffled([...fresh, ...extra], random), before);
  // As que tocaram há pouco completam o fim, da mais antiga para a mais nova.
  const played = songs.filter((s) => playedAt(s) >= 0).sort((a, b) => playedAt(b) - playedAt(a)).slice(0, max - first.length);
  const order = [...first, ...spread(played, [...before, ...first.map((s) => s.artist)])];
  return { uris: order.map((s) => s.uri), liked: extra.length };
}

/** A lista inteira ou, se for grande, páginas sorteadas. */
async function sample(o: Origin): Promise<Item[]> {
  const page = (at: number) => cached(`${o.key}:${at}`, () => o.load(at));
  const { total } = await page(0);
  const pages = shuffled(Array.from({ length: Math.max(1, Math.ceil(total / o.size)) }, (_, i) => i * o.size)).slice(0, PAGES);
  const read = await Promise.allSettled(pages.map(page));
  const items = read.flatMap((r) => (r.status === "fulfilled" ? r.value.items : []));
  const failed = read.find((r) => r.status === "rejected");
  if (!items.length && failed) throw failed.reason;
  return items;
}

/** Playlist, álbum ou curtidas tocando pelo Spotify. */
export function contextOrigin(uri?: string | null): Origin | undefined {
  const [, kind, id] = uri?.split(":") ?? [];
  if (kind === "playlist") return { key: `playlist:${id}`, size: 100, load: (o) => lib.playlistItems(id, o), context: uri! };
  if (kind === "album") return { key: `album:${id}`, size: 50, load: async (o) => lib.album(id, o).then((d) => ({ ...d.page, info: d.info })), context: uri! };
  // "spotify:user:<id>:collection", conforme o aplicativo oficial.
  if (uri && /:collection$/.test(uri)) return LIKED_ORIGIN;
}
/** Uma lista mandada pelo Sintron não tem endereço de verdade. */
const hasContext = () => /^spotify:(playlist|album|artist|show|user|collection)\b/.test(player.state?.context ?? "");
/** Se outra lista começou a tocar (até em outro aplicativo), ele já não vale. */
export const smartOn = computed(() => !!smart.value && !player.state?.external && !hasContext());

/** Monta e toca. `keep`: a música atual continua de onde está. */
async function start(own: Item[], items: Item[], origin: Origin | undefined, keep: boolean): Promise<string> {
  // Sem o histórico, a ordem só não evita as recentes.
  const history = await cached("home:recent", lib.recent, 60_000, "quiet").then((p) => p.items.map(songOf), () => [] as Song[]);
  const now = currentSong();
  const order = smartOrder(own, now ? [now, ...history] : history, origin === LIKED_ORIGIN ? [] : likedSongs(), keep ? now : null);
  if (!order.uris.length) throw "não há outras músicas que dê para tocar nesta lista";
  const uris = keep && now ? [now.uri, ...order.uris] : order.uris;
  // O aleatório do Spotify embaralharia a ordem montada.
  const s = player.state;
  if (s?.active && s.shuffle) await lib.setShuffle(false);
  await replay(() => lib.playTracks(uris, keep ? positionAt() : 0), keep);
  setSource(uris);
  smart.value = { own, items, origin };
  // Parado, não dá para saber se o aleatório ficou ligado da última vez.
  if (!s?.active) await lib.setShuffle(false).catch(() => {});
  if (s?.repeat === 2 && !keep) await lib.setRepeat("off").catch(() => {});
  return `${order.uris.length} ${order.uris.length === 1 ? "música" : "músicas"}${order.liked ? `, ${order.liked} das suas curtidas` : ""}`;
}
/** Trocar a lista faz o Spotify tocar: se estava pausado, pausa de novo. */
async function replay(play: () => Promise<void>, keep: boolean) {
  const paused = keep && player.state?.paused;
  await play();
  if (paused) await api.pause();
}

/** Botão da lista: começa do zero. `items`: a ordem dela, para quando desligar. Devolve o texto do aviso. */
export const playSmart = async (origin: Origin, items: Item[]) => start(await sample(origin), items, origin, false);

/** Botão da barra: mistura o que vem depois da música atual, seja qual for a lista. */
export async function startSmart(): Promise<string> {
  let origin = contextOrigin(player.state?.context);
  let { items } = playedFrom;
  if (!origin && !hasContext()) origin = playedFrom.origin;
  if (origin) {
    // As playlists feitas pelo Spotify não podem ser lidas por outros apps: sobra a fila.
    const own = await sample(origin).catch(() => null);
    if (own) return start(own, items, origin, true);
  }
  if (!items.length || hasContext()) {
    const q = await lib.queue();
    items = [...(q.current ? [q.current] : []), ...q.next];
    origin = undefined;
  }
  return start(items, items, origin, true);
}

/** Volta à ordem da lista, a partir da música atual. */
export async function stopSmart() {
  const on = smart.value;
  const now = currentSong();
  if (!on || !now) return;
  // O Spotify pode tocar outra versão da mesma música: vale o endereço que está na lista.
  const here = (list: Item[]) => list.findIndex((t) => sameSong(songOf(t), now));
  const context = on.origin?.context;
  if (context) {
    const at = here(on.own);
    if (at < 0) throw "esta música veio das suas curtidas: desligue na próxima, para voltar à lista";
    await replay(() => lib.playContext(context, on.own[at].uri, positionAt()), true);
  } else {
    // Na última da lista (ou fora dela), segue do começo.
    const uris = (from: number) => on.items.slice(from).filter((t) => t.playable && !sameSong(songOf(t), now)).map((t) => t.uri);
    const after = uris(here(on.items) + 1);
    const rest = after.length ? after : uris(0);
    await replay(() => lib.playTracks([now.uri, ...rest].slice(0, 100), positionAt()), true);
  }
  const songs = on.items.filter((t) => t.playable);
  setSource(songs.map((t) => t.uri), songs, context ? undefined : on.origin);
}
