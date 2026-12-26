// Aleatório inteligente: o do Spotify não é oferecido a outros apps (conferido em 26/12/2026), então a ordem é
// montada aqui. Espaça os artistas, deixa para o fim o que tocou há pouco e mistura curtidas dos mesmos artistas.
import { cached, lib, likedSongs, sameSong, songOf, unique, type Item, type Page, type Song } from "./library";
import { currentSong, player } from "./player";
import { setSource } from "./queue";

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

/** `recent`: mais recentes primeiro. `liked`: curtidas para misturar. */
export function smartOrder(items: Item[], recent: Song[], liked: Song[], random: Random = Math.random) {
  const list = unique(items.filter((t) => t.kind === "track" && t.playable));
  const songs = list.map((t) => ({ ...songOf(t), artist: (t.artists[0]?.name ?? t.subtitle).toLowerCase() }));
  const playedAt = (s: Song) => recent.findIndex((r) => sameSong(r, s));

  // Só curtidas de artistas que já estão na lista: uma qualquer quebraria o clima dela.
  const artists = [...new Set(songs.map((s) => s.artist))];
  const guests = shuffled(liked, random).flatMap((s) => {
    const names = s.artists.toLowerCase();
    const artist = artists.find((a) => a && (names === a || names.startsWith(`${a}, `)));
    return artist && s.uri.startsWith("spotify:track:") && playedAt(s) < 0 && !songs.some((x) => sameSong(x, s)) ? [{ ...s, artist }] : [];
  });
  const extra = guests.slice(0, Math.floor(Math.min(songs.length, MAX) / MIX));

  const fresh = shuffled(songs.filter((s) => playedAt(s) < 0), random).slice(0, MAX - extra.length);
  const first = spread(shuffled([...fresh, ...extra], random));
  // As que tocaram há pouco completam o fim, da mais antiga para a mais nova.
  const played = songs.filter((s) => playedAt(s) >= 0).sort((a, b) => playedAt(b) - playedAt(a)).slice(0, MAX - first.length);
  const order = [...first, ...spread(played, first.map((s) => s.artist))];
  return { uris: order.map((s) => s.uri), liked: extra.length };
}

/** A lista inteira ou, se for grande, páginas sorteadas. `key` e `size` são os mesmos da tela, para usar o que ela já leu. */
async function sample(key: string, size: number, total: number, load: (offset: number) => Promise<Page>): Promise<Item[]> {
  const pages = shuffled(Array.from({ length: Math.max(1, Math.ceil(total / size)) }, (_, i) => i * size)).slice(0, PAGES);
  const read = await Promise.allSettled(pages.map((o) => cached(`${key}:${o}`, () => load(o))));
  const items = read.flatMap((r) => (r.status === "fulfilled" ? r.value.items : []));
  const failed = read.find((r) => r.status === "rejected");
  if (!items.length && failed) throw failed.reason;
  return items;
}

/** Toca a lista no aleatório inteligente. Devolve o texto do aviso. */
export async function playSmart(from: { key: string; size: number; total: number; load: (offset: number) => Promise<Page>; mixLiked: boolean }): Promise<string> {
  const [items, history] = await Promise.all([
    sample(from.key, from.size, from.total, from.load),
    // Sem o histórico, a ordem só não evita as recentes.
    cached("home:recent", lib.recent, 60_000, "quiet").then((p) => p.items.map(songOf), () => [] as Song[]),
  ]);
  const now = currentSong();
  const { uris, liked } = smartOrder(items, now ? [now, ...history] : history, from.mixLiked ? likedSongs() : []);
  if (!uris.length) throw "não há músicas que dê para tocar nesta lista";
  // O aleatório do Spotify embaralharia a ordem montada.
  const s = player.state;
  if (s?.active && s.shuffle) await lib.setShuffle(false);
  await lib.playTracks(uris);
  setSource(uris);
  // Parado, não dá para saber se o aleatório ficou ligado da última vez.
  if (!s?.active) await lib.setShuffle(false).catch(() => {});
  if (s?.repeat === 2) await lib.setRepeat("off").catch(() => {});
  return `${uris.length} ${uris.length === 1 ? "música" : "músicas"}${liked ? `, ${liked} das suas curtidas` : ""}`;
}
