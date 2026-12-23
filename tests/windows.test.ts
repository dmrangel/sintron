import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import DesktopSettings from "../src/components/DesktopSettings.vue";
import { recording, shortcutLabel, shortcutOf, type DesktopSettings as Settings } from "../src/desktop";

let saved: Settings;
let fail = false;
let w: VueWrapper;
const sent = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const press = (init: KeyboardEventInit) => {
  const e = new KeyboardEvent("keydown", { cancelable: true, bubbles: true, ...init });
  window.dispatchEvent(e);
  return e;
};
const button = () => w.get("[aria-label='Mudar o atalho: Próxima']");

beforeEach(async () => {
  fail = false;
  recording.value = null;
  saved = { quit_on_close: false, autostart: false, shortcuts: { enabled: true, keys: { toggle: "Ctrl+Alt+Space", next: "Ctrl+Alt+ArrowRight" } }, errors: { toggle: "já está em uso" } };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { settings: Settings }) => {
    if (cmd === "desktop_get") return saved;
    if (cmd === "desktop_set") {
      if (fail) throw "não deu";
      return (saved = a.settings);
    }
  });
  w = mount(DesktopSettings, { attachTo: document.body });
  await flushPromises();
});
afterEach(() => w.unmount());

test("teclas viram atalho só com Ctrl, Alt ou Win", () => {
  const e = (o: KeyboardEventInit) => shortcutOf(new KeyboardEvent("keydown", o));
  expect(e({ code: "KeyM", ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+KeyM");
  expect(e({ code: "ControlLeft", ctrlKey: true })).toBe(null);
  expect(e({ code: "KeyM", shiftKey: true })).toBe(null);
  expect(shortcutLabel("Ctrl+Alt+ArrowRight")).toBe("Ctrl + Alt + →");
  expect(shortcutLabel("Super+KeyM")).toBe("Win + M");
});

test("gravar um atalho solta os outros e salva; o recusado aparece", async () => {
  expect(w.text()).toContain("já está em uso");
  await button().trigger("click");
  expect(sent("desktop_recording")).toEqual([{ on: true }]);
  press({ code: "ControlLeft", key: "Control", ctrlKey: true });
  expect(sent("desktop_set").length).toBe(0);
  expect(press({ code: "KeyM", key: "m", ctrlKey: true, altKey: true }).defaultPrevented).toBe(true);
  await flushPromises();
  expect(saved.shortcuts.keys.next).toBe("Ctrl+Alt+KeyM");
  expect(button().text()).toBe("Ctrl + Alt + M");
});

test("Esc cancela e volta a registrar; Delete tira o atalho", async () => {
  await button().trigger("click");
  press({ code: "Escape", key: "Escape" });
  await flushPromises();
  expect(sent("desktop_recording")).toEqual([{ on: true }, { on: false }]);
  expect(sent("desktop_set").length).toBe(0);
  await button().trigger("click");
  press({ code: "Delete", key: "Delete" });
  await flushPromises();
  expect(saved.shortcuts.keys.next).toBe("");
  expect(button().text()).toBe("Nenhum");
});

test("opção recusada volta ao que está valendo", async () => {
  fail = true;
  const box = w.findAll("input")[1];
  await box.setValue(true);
  await flushPromises();
  expect(sent("desktop_set")[0].settings.autostart).toBe(true);
  expect(sent("desktop_get").length).toBe(2);
  expect((w.findAll("input")[1].element as HTMLInputElement).checked).toBe(false);
});
