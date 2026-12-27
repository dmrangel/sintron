// Reordenar a fila. A Web API só adiciona no fim (conferido em 23/12/2026), então mandamos tocar de novo a
// lista na ordem nova, a partir do ponto em que a música atual está.
import { shallowRef } from "vue";
import { lib, type Item, type Page } from "./library";
import { api, djPlaying, player, positionAt } from "./player";

/** URIs da última lista que o app mandou tocar: a fila do Spotify só mostra as próximas. */
let source: string[] = [];
/** De onde sai a lista inteira, página a página. `key` e `size` são os das telas, para usar o que elas já leram. */
export interface Origin {
  key: string;
  size: number;
  load: (offset: number) => Promise<Page>;
  /** Playlist ou álbum: para voltar à ordem dele. */
  context?: string;
}
/** A lista em que o usuário mandou tocar, na ordem dela. */
export let playedFrom: { items: Item[]; origin?: Origin } = { items: [] };
/** Aleatório inteligente ligado: as músicas da lista (`own`) e a ordem a que ele volta ao desligar. */
export const smart = shallowRef<{ own: Item[]; items: Item[]; origin?: Origin } | null>(null);
export function setSource(uris: string[], items: Item[] = [], origin?: Origin) {
  source = uris;
  playedFrom = { items, origin };
  smart.value = null;
}
export const LIKED_ORIGIN: Origin = { key: "liked", size: 50, load: (o) => lib.liked(o) };

/** O que tocar: atual, fila na ordem nova e o resto da lista de origem, até 100. */
export function newOrder(current: string, next: string[], from: string[], shuffle: boolean) {
  // O ponto mais cedo da lista de origem que ainda está por tocar. Usar o mais tarde pulava músicas quando
  // uma do fim da lista tinha sido posta na fila. Nada em comum: não dá para saber o que viria depois.
  const places = [current, ...next].map((u) => from.indexOf(u)).filter((i) => i >= 0);
  const used = new Set([current, ...next]);
  const rest = !places.length ? [] : from.slice(shuffle ? 0 : Math.min(...places)).filter((u) => !used.has(u));
  if (shuffle) rest.sort(() => Math.random() - 0.5);
  return [current, ...next, ...rest].slice(0, 100);
}

/** Tocar uma música da fila: ela e o que vem depois, seguindo pela lista de origem (a fila só mostra 20). */
export async function playFromQueue(next: Item[], i: number) {
  const uris = next.slice(i).filter((t) => t.playable).map((t) => t.uri);
  await lib.playTracks(newOrder(uris[0], uris.slice(1), source, player.state?.shuffle ?? false));
}

export async function applyOrder(next: Item[]) {
  const s = player.state;
  if (!s?.track || !s.active) throw "toque algo no Sintron antes de mover a fila";
  // Mandar uma lista nova encerraria o DJ.
  if (djPlaying()) throw "o DJ escolhe a ordem: não dá para mover a fila dele";
  const current = s.track.uri;
  const uris = newOrder(current, next.filter((i) => i.playable && i.uri !== current).map((i) => i.uri), source, s.shuffle);
  // Com o aleatório ligado o Spotify embaralharia a ordem escolhida.
  if (s.shuffle) await lib.setShuffle(false);
  await lib.playTracks(uris, positionAt());
  if (s.paused) await api.pause();
  source = uris;
}
