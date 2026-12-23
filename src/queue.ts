// Reordenar a fila. A Web API só adiciona no fim (conferido em 23/12/2026), então mandamos tocar de novo a
// lista na ordem nova, a partir do ponto em que a música atual está.
import { lib, type Item } from "./library";
import { api, player } from "./player";

/** URIs da última lista que o app mandou tocar: a fila do Spotify só mostra as próximas. */
let source: string[] = [];
export const setSource = (uris: string[]) => (source = uris);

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

export async function applyOrder(next: Item[]) {
  const s = player.state;
  if (!s?.track || !s.active) throw "toque algo no Sintron antes de mover a fila";
  const current = s.track.uri;
  const uris = newOrder(current, next.filter((i) => i.playable && i.uri !== current).map((i) => i.uri), source, s.shuffle);
  // Com o aleatório ligado o Spotify embaralharia a ordem escolhida.
  if (s.shuffle) await lib.setShuffle(false);
  const now = player.state ?? s;
  const position = now.paused ? now.position : Math.min(now.position + (Date.now() - now.ts), now.duration);
  await lib.playTracks(uris, position);
  if (s.paused) await api.pause();
  source = uris;
}
