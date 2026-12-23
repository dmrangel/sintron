"""Mede a RAM do WebView2 da interface e a fluidez da rolagem com diferentes flags.

    ..\\.venv\\Scripts\\python.exe ui_ram_bench.py [config ...]

Abre o sintron.exe de release, percorre as telas (sem tocar música), mede e fecha pela janela.
Usa a conta real: cada rodada faz ~7 chamadas de leitura à Web API.
"""
import asyncio
import json
import os
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import websockets

EXE = Path(__file__).resolve().parents[3] / "src-tauri" / "target" / "release" / "sintron.exe"
FEAT = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection"
CONFIGS = {
    "base": "",
    "gpu-no-processo": "--in-process-gpu",
    "sem-gpu": "--disable-gpu",
    "sem-gpu+": f"--disable-gpu --disable-gpu-compositing --disable-extensions --disable-breakpad --js-flags=--max-old-space-size=128 {FEAT},Translate,SpareRendererForSitePerProcess",
}
MEM = r"""
$p = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like '*dev.sintron.app*' }
$r = foreach ($x in $p) { $g = Get-Process -Id $x.ProcessId -EA SilentlyContinue; if ($g) {
  $k = if ($x.CommandLine -match '--type=(\S+)') { $Matches[1] } else { 'browser' }
  if ($x.CommandLine -match '--utility-sub-type=(\S+)') { $k = $Matches[1].Split('.')[-1] }
  [pscustomobject]@{ k = $k; m = $g.PrivateMemorySize64; c = $g.CPU } } }
@($r) | ConvertTo-Json -Compress"""
JS = """(async()=>{const w=ms=>new Promise(r=>setTimeout(r,ms));
const nav=t=>[...document.querySelectorAll('aside button')].find(b=>b.textContent.trim()==t).click();
for(let i=0;i<20&&!document.querySelector('aside');i++)await w(250); await w(2500);
nav('Playlists');await w(1800);document.querySelector('main .grid button').click();await w(1500);
nav('Curtidas');await w(1800);const m=document.querySelector('main');
const d=[];let last=performance.now();const end=last+3000;
await new Promise(res=>{const f=t=>{d.push(t-last);last=t;m.scrollTop+=14;t<end?requestAnimationFrame(f):res()};requestAnimationFrame(f)});
d.shift();d.sort((a,b)=>a-b);const n=document.querySelectorAll('main li').length;nav('Equalizador');await w(1200);
return {itens:n,fps:Math.round(1000*d.length/d.reduce((a,b)=>a+b,0)),pior5:Math.round(d[Math.floor(d.length*.95)])}})()"""


def ps(cmd):
    return subprocess.run(["powershell", "-NoProfile", "-Command", cmd], capture_output=True, text=True).stdout.strip()


async def drive():
    for _ in range(40):
        try:
            tabs = json.loads(urllib.request.urlopen("http://127.0.0.1:9224/json/list", timeout=1).read())
            page = next(t for t in tabs if t["type"] == "page" and "tauri.localhost" in t["url"])
            time.sleep(1.5)  # a navegação inicial destrói o contexto
            break
        except Exception:
            time.sleep(0.4)
    async with websockets.connect(page["webSocketDebuggerUrl"], max_size=None) as ws:
        await ws.send(json.dumps({"id": 1, "method": "Runtime.evaluate", "params": {"expression": JS, "awaitPromise": True, "returnByValue": True}}))
        while True:
            m = json.loads(await asyncio.wait_for(ws.recv(), 40))
            if m.get("id") == 1:
                return m["result"]["result"].get("value", m["result"])


def close():
    ps("Get-Process sintron -EA SilentlyContinue | ForEach-Object { [void]$_.CloseMainWindow() }")
    for _ in range(30):
        if ps("@(Get-Process sintron -EA SilentlyContinue).Count") == "0":
            return
        time.sleep(0.4)


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    close()
    for name in sys.argv[1:] or CONFIGS:
        env = {**os.environ, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port=9224 {CONFIGS[name]}"}
        subprocess.Popen([EXE], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            r = asyncio.run(drive())
            time.sleep(3)
            rows = json.loads(ps(MEM))
            print(f"{name:<16}{round(sum(x['m'] for x in rows) / 2**20):>4} MB  CPU {sum(x['c'] or 0 for x in rows):.1f} s  {r}  "
                  + " ".join(f"{x['k']}={round(x['m'] / 2**20)}" for x in sorted(rows, key=lambda x: -x["m"])), flush=True)
        finally:
            close()
            time.sleep(1)


if __name__ == "__main__":
    main()
