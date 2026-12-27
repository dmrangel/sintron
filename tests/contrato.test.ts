// A tela e o programa conversam por nome: um erro de digitação só apareceria no clique, com o app aberto.
import { expect, test } from "vitest";

const text = (files: Record<string, unknown>) => Object.values(files).join("\n");
const ui = text(import.meta.glob(["../src/**/*.ts", "../src/**/*.vue"], { query: "?raw", import: "default", eager: true }));
const rust = text(import.meta.glob("../src-tauri/src/**/*.rs", { query: "?raw", import: "default", eager: true }));
const main = text(import.meta.glob("../src-tauri/src/main.rs", { query: "?raw", import: "default", eager: true }));

const registered = [...main.slice(main.indexOf("generate_handler![")).split("]")[0].matchAll(/\w+::(\w+)/g)].map((m) => m[1]);
/** Os nomes dos argumentos, sem o que está dentro de parênteses. */
const keys = (args = "") => {
  while (/\([^()]*\)/.test(args)) args = args.replace(/\([^()]*\)/g, "");
  return args.split(",").map((a) => a.split(":")[0].trim()).filter(Boolean);
};
const calls = [...ui.matchAll(/invoke(?:<[^(]*>)?\(\s*"(\w+)"(?:,\s*\{([^}]*)\})?/g)].map((m) => ({ name: m[1], args: keys(m[2]) }));
const camel = (s: string) => s.replace(/_(\w)/g, (_, c) => c.toUpperCase());
function wants(name: string) {
  const sig = rust.match(new RegExp(`pub (?:async )?fn ${name}\\(([^)]*(?:\\([^)]*\\)[^)]*)*)\\)`))?.[1];
  if (sig === undefined) throw new Error(`${name} não existe no programa`);
  const own = sig.replace(/<[^<>]*>/g, "<>").replace(/<[^<>]*>/g, "").split(",").map((a) => a.trim().replace(/^mut /, "")).filter((a) => a && !/: (tauri::)?(AppHandle|State|Window|WebviewWindow|Channel|ipc::Channel)/.test(a));
  return own.map((a) => ({ name: camel(a.split(":")[0].trim()), optional: /: Option/.test(a) }));
}

test("todo pedido da tela existe no programa, com os mesmos argumentos", () => {
  expect(calls.length).toBeGreaterThan(50);
  for (const c of calls) {
    expect(registered, c.name).toContain(c.name);
    const args = wants(c.name);
    for (const a of c.args) expect(args.map((x) => x.name), `${c.name}: argumento a mais`).toContain(a);
    for (const a of args.filter((x) => !x.optional)) expect(c.args, `${c.name}: falta argumento`).toContain(a.name);
  }
});

test("nada no programa ficou sem uso na tela", () => {
  expect(registered.filter((r) => !calls.some((c) => c.name === r))).toEqual([]);
});

test("todo aviso do programa é escutado com o mesmo nome", () => {
  const sent = new Set([...rust.matchAll(/\.emit(?:_to\(\s*"\w+",|\()\s*"([\w-]+)"/g)].map((m) => m[1]));
  const heard = new Set([...ui.matchAll(/listen(?:<[^(]*>)?\(\s*"([\w-]+)"/g)].map((m) => m[1]));
  // "dsp-log" vai só para o registro.
  expect([...heard].filter((h) => !sent.has(h))).toEqual([]);
  expect([...sent].filter((s) => !heard.has(s) && s !== "dsp-log")).toEqual([]);
});
