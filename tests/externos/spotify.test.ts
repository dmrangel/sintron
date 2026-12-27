// Compara o que o Sintron pede com a descrição oficial da API do Spotify para o nosso nível ("Personal").
// Precisa de internet; não usa conta nem cota. npm run test:externos
import { beforeAll, expect, test } from "vitest";
import commands from "../../src-tauri/src/commands.rs?raw";
import library from "../../src-tauri/src/library.rs?raw";

const SPEC = "https://developer.spotify.com/reference/web-api/open-api-schema-personal.yaml";
let yaml: string;
let paths: Map<string, Map<string, string>>;

beforeAll(async () => {
  yaml = await fetch(SPEC).then((r) => (r.ok ? r.text() : Promise.reject(new Error(`${SPEC}: ${r.status}`))));
  const all = yaml.slice(yaml.search(/^paths:/m)).split(/^(?=\S)/m)[0];
  paths = new Map(
    all.split(/^ {2}(?=\/)/m).slice(1).map((p) => [
      p.slice(0, p.indexOf(":")),
      new Map(p.split(/^ {4}(?=(?:get|put|post|delete):)/m).slice(1).map((m) => [m.slice(0, m.indexOf(":")).toUpperCase(), m])),
    ]),
  );
}, 40_000);

const code = [library, commands].map((s) => s.split("#[cfg(test)]")[0]).join("\n");
/** Endereço → regra: {id}, {kind} e {} casam com qualquer parâmetro. */
const rule = (path: string) => new RegExp(`^${path.replace(/\{\w*\}/g, "\\{\\w+\\}")}$`);
const find = (path: string) => [...paths].find(([p]) => rule(path).test(p))?.[1];

const used = [
  ...[...code.matchAll(/get\(\s*app(?:\.clone\(\))?,\s*(?:format!\()?"(\/[^"]*)"/g)].map((m) => ({ method: "GET", path: m[1] })),
  ...[...code.matchAll(/Method::(\w+),\s*(?:&?format!\()?"(\/[^"]*)"/g)].map((m) => ({ method: m[1], path: m[2] })),
  { method: "PUT", path: "/me/library" },
  { method: "DELETE", path: "/me/library" },
];

test("todo endereço que o Sintron chama existe no nosso nível", () => {
  expect(used.length).toBeGreaterThan(24);
  for (const u of used) expect(find(u.path)?.has(u.method), `${u.method} ${u.path}`).toBe(true);
});

test("nenhum pedido passa do limite de itens", () => {
  const pages = [...code.matchAll(/get\(\s*app(?:\.clone\(\))?,\s*(?:format!\()?"(\/[^"]*)"[^;]*?paging\((\d+)/g)].map((m) => ({ path: m[1], n: Number(m[2]) }));
  expect(pages.length).toBeGreaterThan(5);
  for (const { path, n } of [...pages, { path: "/search", n: 10 }]) {
    const get = find(path)!.get("GET")!;
    // Escrito no próprio pedido ou numa ficha comum ("QueryLimit").
    const own = get.split(/- name: /).find((p) => p.startsWith("limit"));
    const shared = get.match(/parameters\/(\w*Limit\w*)/)?.[1];
    const limit = own ?? (shared && yaml.split(new RegExp(`^ {4}${shared}:`, "m"))[1]?.split(/^ {4}\w/m)[0]);
    expect(limit, `${path} não aceita limit`).toBeTruthy();
    const max = Number((limit as string).match(/maximum: (\d+)/i)?.[1]);
    expect(max, `${path}: limite não achado`).toBeGreaterThan(0);
    expect(n, path).toBeLessThanOrEqual(max);
  }
});
