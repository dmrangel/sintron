// TESTES.md é a lista do que cada parte faz e de onde isso é conferido. Arquivo novo sem linha lá, ou teste citado que sumiu, falha aqui.
import { expect, test } from "vitest";
import list from "../TESTES.md?raw";

const names = (files: Record<string, unknown>) => Object.keys(files).map((f) => f.replace(/^(\.\.\/|\.\/)/, ""));
const sources = names(import.meta.glob(["../src/**/*.{ts,vue}", "../src-tauri/src/**/*.rs", "../src-tauri/player/*.html", "!../src/env.d.ts"], { query: "?raw" }));
const suites = names(import.meta.glob(["./**/*.test.ts"], { query: "?raw" }));
const rust = Object.values(import.meta.glob("../src-tauri/src/**/*.rs", { query: "?raw", import: "default", eager: true })).join("\n");
const rustTests = new Set([...rust.matchAll(/#\[test\](?:\s*#\[[^\]]*\])*\s*fn (\w+)/g)].map((m) => m[1]));

/** Linhas da tabela: | arquivos | o que é conferido | testes | */
const rows = list.split("\n").filter((l) => /^\| `src/.test(l)).map((l) => l.split("|").map((c) => c.trim()));
const quoted = (cell: string) => [...cell.matchAll(/`([^`]+)`/g)].map((m) => m[1]);

test("toda parte do Sintron está na lista, com um teste ou o motivo de não ter", () => {
  const listed = rows.flatMap((r) => quoted(r[1]));
  expect(sources.length).toBeGreaterThan(60);
  expect(sources.filter((s) => !listed.includes(s))).toEqual([]);
  expect(listed.filter((l) => !sources.includes(l))).toEqual([]);
  for (const r of rows) expect(quoted(r[3]).length > 0 || r[3].startsWith("Sem teste:"), r[1]).toBe(true);
});

test("todo teste citado existe, e todo teste está citado", () => {
  const cited = new Set(rows.flatMap((r) => quoted(r[3])));
  const known = new Set([...suites, ...rustTests]);
  expect([...cited].filter((c) => !known.has(c))).toEqual([]);
  expect([...known].filter((k) => !cited.has(k) && k !== "lista.test.ts")).toEqual([]);
});
