// Estado do player (vem da página do SDK via evento "player-state") e comandos do backend.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { reactive } from "vue";
import { dspState } from "./dsp";
import { notify } from "./library";

export interface Track {
  uri: string;
  name: string;
  artists: string;
  album: string | null;
  image: string | null;
  /** Modo sem Premium: número da capa, que é pedida à parte, uma vez por música. */
  cover?: number | null;
}

export interface PlayerState {
  device_id: string | null;
  ready: boolean;
  active: boolean;
  paused: boolean;
  position: number;
  duration: number;
  shuffle: boolean;
  repeat: 0 | 1 | 2;
  /** De qual lista vem a música. */
  context?: string | null;
  ts: number;
  track: Track | null;
  error?: string;
  /** Quem toca é o aplicativo do Spotify (modo sem Premium). */
  external?: boolean;
  /** Por que o som do aplicativo não passa pelo Sintron. */
  route_error?: string | null;
}

export interface Status {
  client_id: string | null;
  logged_in: boolean;
  device_ready: boolean;
  needs_relogin: boolean;
  redirect_uri: string;
  app_mode?: boolean;
}

export const player = reactive<{ state: PlayerState | null; logs: { at: number; text: string }[] }>({ state: null, logs: [] });

let cover = { id: 0, image: null as string | null };
/** A capa mandada junto de cada estado enchia a memória da tela até travar (26/12/2026). */
function withCover(s: PlayerState): PlayerState {
  const id = s.track?.cover;
  if (!s.track || !id) return s;
  if (id !== cover.id) {
    const mine: typeof cover = { id, image: null };
    cover = mine;
    api.appCover(id).then((image) => {
      mine.image = image;
      if (player.state?.track?.cover === id) player.state.track.image = image;
    }, () => {});
  }
  return { ...s, track: { ...s.track, image: cover.image } };
}

export function startListening(onLogout = () => {}) {
  listen<PlayerState>("player-state", (e) => {
    player.state = withCover(e.payload);
  });
  listen<string>("player-log", (e) => {
    player.logs = [...player.logs.slice(-99), { at: Date.now(), text: e.payload }];
  });
  // Sessão vencida: o backend já descartou o login.
  listen("logged-out", onLogout);
  // Teclas de mídia, bandeja e atalhos globais agem no backend.
  listen<string>("notice", (e) => notify(e.payload, true));
  listen<number>("volume", (e) => (dspState.volume = e.payload));
}

export const api = {
  status: () => invoke<Status>("app_status"),
  setClientId: (clientId: string) => invoke<void>("set_client_id", { clientId }),
  setAppMode: (on: boolean) => invoke<void>("set_app_mode", { on }),
  copiedClientId: () => invoke<string | null>("copied_client_id"),
  openSpotifyDashboard: () => invoke<void>("open_spotify_dashboard"),
  login: () => invoke<void>("login"),
  logout: () => invoke<void>("logout"),
  playUri: (input: string) => invoke<string>("play_uri", { input }),
  transferHere: () => invoke<void>("transfer_here"),
  appCover: (id: number) => invoke<string | null>("app_cover", { id }),
  openLog: () => invoke<void>("open_log"),
  openSpotifyApp: () => invoke<void>("open_spotify_app"),
  openLyrics: () => invoke<void>("open_lyrics"),
  pause: () => invoke<void>("pause"),
  resume: () => invoke<void>("resume"),
  next: () => invoke<void>("next"),
  prev: () => invoke<void>("prev"),
  seek: (positionMs: number) => invoke<void>("seek", { positionMs: Math.round(positionMs) }),
  setVolume: (percent: number) => invoke<void>("set_volume", { percent: Math.round(percent) }),
};

/** Modo sem Premium antes da primeira notícia do aplicativo: a tela já precisa saber em que modo está. */
export const waitingApp = (): PlayerState => ({
  device_id: null, ready: false, active: false, paused: true, position: 0, duration: 0, shuffle: false, repeat: 0, ts: 0, track: null, external: true,
});

/** O DJ do Spotify é uma lista com este endereço, igual para todas as contas (testado em 26/12/2026). */
export const DJ_URI = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq";
export const djPlaying = () => player.state?.context === DJ_URI;

/** Posição agora, em ms: a página do SDK só informa a cada 1 s, o resto é interpolado. */
export function positionAt(now = Date.now()) {
  const s = player.state;
  if (!s) return 0;
  return Math.min(s.paused ? s.position : s.position + (now - s.ts), s.duration);
}

/** Como nos outros players: depois de 3 s volta ao começo da música; antes disso, vai para a anterior. */
export const previous = () => (positionAt() > 3000 ? api.seek(0) : api.prev());

/** A faixa atual no formato usado para reconhecer a mesma música nas listas. */
export function currentSong() {
  const s = player.state;
  return s?.track && !s.external ? { uri: s.track.uri, name: s.track.name, artists: s.track.artists, ms: s.duration } : null;
}

export function fmtTime(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
