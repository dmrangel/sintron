// Leva os erros da tela para o registro de problemas (src-tauri/src/logbook.rs).
import { invoke } from "@tauri-apps/api/core";

let left = 30;
/** No máximo 30 por minuto: um erro em laço não pode pesar mais que o problema. */
export function report(text: string) {
  if (left-- > 0) invoke("log_ui", { text: text.slice(0, 1500) })?.catch(() => {});
}
const text = (e: unknown) => (e instanceof Error ? `${e.message} ${e.stack ?? ""}` : String(e));

export function startReport() {
  window.addEventListener("error", (e) => report(`erro: ${text(e.error ?? e.message)}`));
  window.addEventListener("unhandledrejection", (e) => report(`erro: ${text(e.reason)}`));
  // Se a tela travar, isto para, e o registro anota.
  const alive = () => invoke("ui_alive")?.catch(() => {});
  alive();
  setInterval(alive, 5000);
  setInterval(() => (left = 30), 60_000);
}
export const onVueError = (e: unknown, _: unknown, where: string) => {
  console.error(e);
  report(`erro na tela (${where}): ${text(e)}`);
};
