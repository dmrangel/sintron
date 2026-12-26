import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

import SetupCard from "../src/components/SetupCard.vue";
import EqPage from "../src/components/EqPage.vue";
import OutputMenu from "../src/components/OutputMenu.vue";
import { dspState } from "../src/dsp";
import { player, type Status } from "../src/player";
import { presetPlano } from "./preset";

const ID = "0123456789abcdef0123456789abcdef";
const status = (client_id: string | null = null): Status => ({ client_id, logged_in: false, device_ready: false, needs_relogin: false, redirect_uri: "http://127.0.0.1:8888/callback" });
let cable: boolean;
let copied: string | null;
let answer: Record<string, () => unknown>;
let w: VueWrapper;
const calls = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).length;
const button = (text: string) => w.findAll("button").find((b) => b.text() === text);
const field = () => w.get("input[placeholder^='Client ID']").element as HTMLInputElement;
const comeBack = async () => (window.dispatchEvent(new Event("focus")), flushPromises());
async function open(what: typeof SetupCard | typeof EqPage | typeof OutputMenu, props = {}) {
  w = mount(what as typeof SetupCard, { props: props as { status: Status }, attachTo: document.body });
  await flushPromises();
}

beforeEach(() => {
  [cable, copied, answer] = [true, null, {}];
  dspState.cable = null;
  player.state = null;
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string) => {
    if (answer[cmd]) return answer[cmd]();
    if (cmd === "cable_installed") return cable;
    if (cmd === "copied_client_id") return copied;
    if (cmd === "dsp_get") return { enabled: true, volume: 100, preset: presetPlano() };
    if (cmd === "dsp_status") return { running: cable, cable };
    if (cmd === "preset_list") return [];
    if (cmd === "audio_outputs") return { chosen: null, current: null, list: [{ name: "Fones", default: true }] };
  });
});
afterEach(() => w.unmount());

test("o Client ID copiado entra sozinho, e só depois de abrir o painel", async () => {
  await open(SetupCard, { status: status() });
  copied = ID;
  await comeBack();
  expect(calls("copied_client_id")).toBe(0);
  await button("Abrir o painel")!.trigger("click");
  await comeBack();
  expect(field().value).toBe(ID);
  // Pode ser o Client secret, que tem o mesmo formato: quem confirma é a pessoa.
  expect(w.get("[role=status]").text()).toContain("Confira");
  expect(calls("login")).toBe(0);
  await button("Entrar")!.trigger("click");
  await flushPromises();
  expect(invoke).toHaveBeenCalledWith("set_client_id", { clientId: ID });
  expect(calls("login")).toBe(1);
});

test("voltar sem copiar nada não apaga o que foi digitado", async () => {
  await open(SetupCard, { status: status() });
  await button("Abrir o painel")!.trigger("click");
  await w.get("input[placeholder^='Client ID']").setValue("abc");
  await comeBack();
  expect(field().value).toBe("abc");
});

// O navegador mostra o erro e não volta: a tela ficava 5 min presa em "Aguardando o navegador".
test("dá para trocar o Client ID com o login esperando", async () => {
  let refuse = (_: string) => {};
  answer.login = () => new Promise((_, no) => (refuse = no));
  await open(SetupCard, { status: status(ID) });
  await button("Entrar com o Spotify")!.trigger("click");
  await flushPromises();
  await button("Trocar o Client ID")!.trigger("click");
  expect(field().value).toBe(ID);
  refuse("login cancelado");
  await flushPromises();
  expect(w.text()).not.toContain("login cancelado");
});

test("o cabo só aparece na entrada quando falta, e não impede de entrar", async () => {
  await open(SetupCard, { status: status() });
  expect(w.text()).not.toContain("VB-CABLE");
  w.unmount();
  cable = false;
  await open(SetupCard, { status: status() });
  expect(button("Abrir o painel")).toBeTruthy();
  answer.install_cable = () => (cable = true);
  await button("Instalar o VB-CABLE")!.trigger("click");
  await flushPromises();
  expect(w.text()).toContain("VB-CABLE instalado");
});

test("instalação recusada ou incompleta diz o que fazer", async () => {
  cable = false;
  await open(SetupCard, { status: status() });
  answer.install_cable = () => Promise.reject("o Windows não abriu o instalador");
  await button("Instalar o VB-CABLE")!.trigger("click");
  await flushPromises();
  expect(w.text()).toContain("o Windows não abriu o instalador");
  answer.install_cable = () => false;
  await button("Instalar o VB-CABLE")!.trigger("click");
  await flushPromises();
  expect(w.text()).toContain("reinicie o computador");
  expect(w.text()).not.toContain("não abriu");
});

test("sem o cabo o equalizador explica, em vez de mandar mexer no Mixer", async () => {
  cable = false;
  await open(EqPage);
  expect(w.text()).toContain("O equalizador precisa do VB-CABLE");
  expect(button("Instalar o VB-CABLE")).toBeTruthy();
  expect(w.text()).not.toContain("Mixer de volume");
  // Com os efeitos à mostra (que não agem sem o cabo), a tela rolava em 1280×720.
  expect(w.find("[role=tablist]").exists()).toBe(false);
});

test("sem o cabo o menu de saídas não oferece o que não funciona", async () => {
  dspState.cable = false;
  await open(OutputMenu);
  await w.get("[aria-label='Saída de áudio']").trigger("click");
  await flushPromises();
  expect(w.text()).toContain("saída padrão do Windows");
  expect(w.findAll("[role=menuitemradio]")).toHaveLength(0);
});
