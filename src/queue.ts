// Reordenar a fila. A Web API só adiciona no fim (conferido em 23/12/2026), então mandamos tocar de novo a
// lista na ordem nova, a partir do ponto em que a música atual está.
import { lib, type Item } from "./library";
import { api, djPlaying, player, positionAt } from "./player";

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
