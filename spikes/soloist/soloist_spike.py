"""Spike: Spotify Soloist no lugar do Edge (tocar direto no "CABLE Input").

    ..\\fase0\\.venv\\Scripts\\python.exe soloist_spike.py preparar   baixa do site oficial e guarda a sua chave
    ..\\fase0\\.venv\\Scripts\\python.exe soloist_spike.py rodar      abre o Soloist tocando no cabo
    ..\\fase0\\.venv\\Scripts\\python.exe soloist_spike.py medir      estado, qualidade, RAM (com ele tocando)

A chave é digitada direto no Soloist (`setup-api-key`, entrada oculta): este script não a lê, não a
mostra e não a grava. Programa, chave, sessão e log ficam em %LOCALAPPDATA%\\Spotron\\soloist, fora do
repositório. O Soloist não pode ser redistribuído: cada usuário baixa do Spotify.
Opções conferidas na documentação (v2.1.0) em 23/12/2026.
"""

import asyncio
import json
import os
import subprocess
import sys
import urllib.request
import winreg
import zipfile
from pathlib import Path

URL = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip"
BASE = Path(os.environ["LOCALAPPDATA"]) / "Spotron" / "soloist"
BIN, DATA, CACHE, LOG = BASE / "bin", BASE / "data", BASE / "cache", BASE / "soloist.log"
WS = "127.0.0.1:12350"
NAME = "Spotron Soloist"
CABLE = ("CABLE Input", "VB-Audio Virtual Cable")


def exe():
    found = next(BIN.rglob("soloist.exe"), None)
    if not found:
        sys.exit("Soloist não encontrado. Rode primeiro: soloist_spike.py preparar")
    return found


def endpoint_id(name, card):
    """ID WASAPI de uma saída ativa, pelo nome que aparece no Windows."""
    root = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render"
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, root) as k:
        for i in range(winreg.QueryInfoKey(k)[0]):
            guid = winreg.EnumKey(k, i)
            with winreg.OpenKey(k, guid) as d, winreg.OpenKey(d, "Properties") as p:
                try:
                    active = winreg.QueryValueEx(d, "DeviceState")[0] == 1
                    n = winreg.QueryValueEx(p, "{a45c254e-df1c-4efd-8020-67d146a850e0},2")[0]
                    c = winreg.QueryValueEx(p, "{b3f8fa53-0004-438e-9003-51a46e139bfc},6")[0]
                except FileNotFoundError:
                    continue
                if active and (n, c) == (name, card):
                    return "{0.0.0.00000000}." + guid
    sys.exit(f"Saída não encontrada: {name} ({card})")


def preparar():
    if not next(BIN.rglob("soloist.exe"), None):
        BIN.mkdir(parents=True, exist_ok=True)
        zip_path = BASE / "soloist.zip"
        print(f"Baixando de {URL} ...")
        urllib.request.urlretrieve(URL, zip_path)
        with zipfile.ZipFile(zip_path) as z:
            for n in z.namelist():
                if not (BIN / n).resolve().is_relative_to(BIN.resolve()):
                    sys.exit(f"Caminho suspeito no zip: {n}")
            z.extractall(BIN)
        zip_path.unlink()
    e = exe()
    subprocess.run([e, "--version"])
    DATA.mkdir(parents=True, exist_ok=True)
    print("\nCole a sua chave do Soloist e aperte Enter (ela não aparece na tela):")
    r = subprocess.run([e, "setup-api-key", "--data-dir", DATA])
    print("Pronto. Pode avisar o Claude." if r.returncode == 0 else f"Falhou (código {r.returncode}).")


def rodar():
    e, dev = exe(), endpoint_id(*CABLE)
    CACHE.mkdir(parents=True, exist_ok=True)
    cmd = [e, "--device-name", NAME, "--data-dir", DATA, "--cache-dir", CACHE, "--cache-size", "100",
           "--audio-device", dev, "--ws", WS, "--initial-volume", "100", "--volume-normalization", "off"]
    print("Saída:", dev, flush=True)
    with open(LOG, "w", encoding="utf-8") as log:
        code = subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT).returncode
    print("Soloist saiu com código", code, "(10 = versão vencida)" if code == 10 else "")


async def _estado():
    import websockets
    async with websockets.connect(f"ws://{WS}") as ws:
        out = {}
        for cmd, tipo in (("get_auth_state", "auth_state"), ("get_state", "playback_state")):
            await ws.send(json.dumps({"type": "command", "command": cmd}))
            while tipo not in out:
                m = json.loads(await asyncio.wait_for(ws.recv(), 5))
                out[m.get("type")] = m
        return out


def medir():
    s = asyncio.run(_estado())
    p = s["playback_state"]
    print("logado:", s["auth_state"].get("logged_in"), "| estado:", p.get("status"), "| qualidade:", p.get("audio_quality"))
    print("posição:", p.get("position"), "| volume:", p.get("volume"))
    ps = ("Get-Process soloist -ErrorAction SilentlyContinue | ForEach-Object { 'soloist.exe: {0:N0} MB privados' "
          "-f ($_.PrivateMemorySize64/1MB) }")
    subprocess.run(["powershell", "-NoProfile", "-Command", ps])


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    cmds = {"preparar": preparar, "rodar": rodar, "medir": medir}
    if len(sys.argv) != 2 or sys.argv[1] not in cmds:
        sys.exit(__doc__)
    cmds[sys.argv[1]]()
