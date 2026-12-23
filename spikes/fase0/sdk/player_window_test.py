"""Teste do player escondido: janelas sempre fora da tela e player que volta sozinho se fechar.

    ..\\.venv\\Scripts\\python.exe player_window_test.py           (Edge direto)
    ..\\.venv\\Scripts\\python.exe player_window_test.py --troca   (imita o Edge que abre outro processo e sai)
    ..\\.venv\\Scripts\\python.exe player_window_test.py --midia   (toca música por ~10 s: teclas de mídia do Windows)

Abre o sintron.exe de release com um perfil de player novo (LOCALAPPDATA temporário) e o login real.
Só o --midia toca música. Feche o Sintron antes de rodar.
"""
import ctypes
import json
import os
import subprocess
import sys
import tempfile
import time
import urllib.request
from ctypes import wintypes as w
from pathlib import Path

from websockets.sync.client import connect

EXE = Path(__file__).resolve().parents[3] / "src-tauri" / "target" / "release" / "sintron.exe"
u = ctypes.WinDLL("user32")
u.GetWindowLongPtrW.restype = ctypes.c_ssize_t


def ps(cmd):
    return subprocess.run(["powershell", "-NoProfile", "-Command", cmd], capture_output=True, text=True).stdout.split()


def windows(pid):
    out = []

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def cb(h, _):
        p = w.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid and u.IsWindowVisible(h):
            t, r = ctypes.create_unicode_buffer(200), w.RECT()
            u.GetWindowTextW(h, t, 200)
            u.GetWindowRect(h, ctypes.byref(r))
            out.append((h, t.value, r.left > -10000, bool(u.GetWindowLongPtrW(h, -20) & 0x80)))
        return True

    u.EnumWindows(cb, 0)
    return out


def media(action="listar", app=""):
    out = subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(Path(__file__).with_name("midia.ps1")), action, app],
                         capture_output=True, text=True, encoding="utf-8").stdout
    return [json.loads(x) for x in out.splitlines() if x.startswith("{")]


def until(cond, limit):
    """Espera a condição valer e devolve o resultado dela (ou o último, se não valer)."""
    end = time.time() + limit
    while not (r := cond()) and time.time() < end:
        time.sleep(0.2)
    return r


def dsp_devices():
    """Os dispositivos da config ativa do CamillaDSP, ou None se ele não está processando."""
    try:
        with connect("ws://127.0.0.1:12340", open_timeout=2) as s:
            s.send('"GetConfigJson"')
            cfg = json.loads(json.loads(s.recv(timeout=2))["GetConfigJson"]["value"])
        return cfg and cfg["devices"]
    except (OSError, TimeoutError, ValueError, KeyError, TypeError):
        return None


def spotify(method, path, body=None):
    token = json.load(open(os.path.expandvars(r"%APPDATA%\Sintron\tokens.json")))["access_token"]
    req = urllib.request.Request("https://api.spotify.com/v1" + path, method=method, data=json.dumps(body).encode() if body else None,
                                 headers={"Authorization": "Bearer " + token, "Content-Type": "application/json"})
    raw = urllib.request.urlopen(req, timeout=15).read()
    return json.loads(raw) if raw.strip().startswith(b"{") else None


def media_keys(check, log):
    """Toca duas curtidas no player e usa os controles de mídia do Windows, como as teclas do teclado."""
    device = log.read_text(encoding="utf-8").split("ready: ")[-1].split()[0]
    tracks = [i["track"] for i in spotify("GET", "/me/tracks?limit=2")["items"]]
    spotify("PUT", f"/me/player/play?device_id={device}", {"uris": [t["uri"] for t in tracks]})
    mine = lambda: next((s for s in media() if "sintron" in s["app"].lower()), {})
    is_now = lambda **k: lambda: (lambda s: s if all(s.get(a) == b for a, b in k.items()) else None)(mine())
    s = until(is_now(estado="Playing", titulo=tracks[0]["name"]), 12) or mine()
    check("Windows mostra a música tocando no Sintron", s.get("titulo") == tracks[0]["name"] and s.get("estado") == "Playing", s.get("app", "sem sessão"))
    check("com artista, capa e duração", bool(s.get("artista") and s.get("capa") and s.get("fim")))
    check("o Edge do player não aparece como dono da mídia", not any("127.0.0.1" in x["app"] for x in media()))
    media("pausar", "sintron")
    check("pausar pelo Windows", bool(until(is_now(estado="Paused"), 6)))
    media("tocar", "sintron")
    check("tocar pelo Windows", bool(until(is_now(estado="Playing"), 6)))
    media("proxima", "sintron")
    check("próxima pelo Windows", bool(until(is_now(titulo=tracks[1]["name"]), 6)))
    media("pausar", "sintron")
    until(is_now(estado="Paused"), 6)


def launcher(folder):
    """Programa que abre o Edge com os mesmos argumentos e encerra na hora (o Edge fica no mesmo job)."""
    src, exe = folder / "l.cs", folder / "lancador.exe"
    src.write_text(r'''using System; using System.Diagnostics;
class L { static void Main() { string c = Environment.CommandLine; int i = c.IndexOf("--app=");
  Process.Start(new ProcessStartInfo(@"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", c.Substring(i)) { UseShellExecute = false }); } }''', encoding="utf-8")
    csc = r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
    subprocess.run([csc, "/nologo", "/target:winexe", f"/out:{exe}", str(src)], check=True, capture_output=True)
    return exe


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    left = json.load(open(os.path.expandvars(r"%APPDATA%\Sintron\tokens.json")))["expires_at"] - time.time()
    if left < 600:
        sys.exit("O token de acesso vence logo e renovar num teste poderia derrubar o login real: abra o Sintron antes.")
    # 23/12/2026: uma compilação falhou e o teste rodou no executável antigo.
    src = EXE.parents[2]
    newest = max(p.stat().st_mtime for d in (src / "src", src / "player") for p in d.rglob("*") if p.is_file())
    if not EXE.exists() or EXE.stat().st_mtime < newest:
        sys.exit("O executável é mais velho que o código: compile antes (npm run tauri build -- --no-bundle).")
    if ps("(Get-Process sintron -EA SilentlyContinue).Id"):
        sys.exit("Feche o Sintron antes de rodar.")
    tmp = tempfile.mkdtemp(prefix="sintron_teste_")
    log = Path(tmp) / "Sintron" / "player.log"
    env = {**os.environ, "LOCALAPPDATA": tmp}
    if "--troca" in sys.argv:
        env["SINTRON_EDGE"] = str(launcher(Path(tmp)))
    app = subprocess.Popen([EXE], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    results = []

    def check(name, ok, info=""):
        results.append(ok)
        print(("ok   " if ok else "ERRO ") + name, info, flush=True)

    def edge():
        # O navegador do perfil de teste, seja quem for o pai dele.
        o = ps(f"(Get-CimInstance Win32_Process | ? {{ $_.Name -eq 'msedge.exe' -and $_.CommandLine -like '*{Path(tmp).name}*' -and $_.CommandLine -notlike '*--type=*' }}).ProcessId")
        return int(o[0]) if o else 0

    def wait_ready(n, limit):
        t = time.time()
        while time.time() - t < limit:
            if log.exists() and log.read_text(encoding="utf-8").count("ready:") >= n:
                return time.time() - t
            time.sleep(0.05)
        return None

    def exposed(pid, secs):
        """Maior tempo contínuo (ms) com alguma janela do player à vista."""
        worst, since, end = 0, None, time.time() + secs
        while time.time() < end:
            if any(on for _, _, on, _ in windows(pid)):
                since = since or time.time()
                worst = max(worst, (time.time() - since) * 1000)
            else:
                since = None
            time.sleep(0.02)
        return round(worst)

    try:
        pid = 0
        while not pid and app.poll() is None:
            pid = edge()
        ms = exposed(pid, 8)
        check("perfil novo: player nunca aparece", ms < 300, f"(à vista por até {ms} ms)")
        check("player pronto", wait_ready(1, 10) is not None)
        # 23/12/2026: com "a padrão" (null), o som não voltava ao fone reconectado.
        d = until(dsp_devices, 8)
        check("o DSP roda com a saída definida pelo nome", bool(d and d["playback"]["device"]), d["playback"]["device"] if d else "(DSP sem config ativa)")
        h = next(h for h, t, *_ in windows(pid) if "Sintron player" in t)
        u.SetWindowPos(h, None, 200, 200, 600, 400, 0x0010)
        ms = exposed(pid, 4)
        check("trazida para a tela: some sozinha", ms < 1500 and not any(on for _, _, on, _ in windows(pid)), f"(à vista por {ms} ms)")
        u.PostMessageW(h, 0x10, 0, 0)  # WM_CLOSE: o que o X da janela faz
        t = wait_ready(2, 25)
        check("player fechado: volta sozinho", t is not None, f"(pronto em {t:.1f} s)" if t else "")
        new = edge()
        check("é outro processo, escondido", bool(new) and new != pid and not any(on for _, _, on, _ in windows(new)))
        check("o app continuou aberto", app.poll() is None)
        # Bandeja. O EXE aberto de novo só avisa o primeiro e sai.
        ui = lambda: [h for h, t, *_ in windows(app.pid) if t == "Sintron"]
        cfg = Path(os.path.expandvars(r"%APPDATA%\Sintron\config.json"))
        if json.loads(cfg.read_text(encoding="utf-8")).get("quit_on_close"):
            sys.exit("Ligue 'Continuar tocando ao fechar a janela' nas Configurações para este teste.")
        check("janela aberta", len(ui()) == 1)
        if ui():
            u.PostMessageW(ui()[0], 0x10, 0, 0)
        check("fechar a janela esconde e não encerra", until(lambda: not ui(), 3) and app.poll() is None and bool(edge()))
        subprocess.run([EXE, "--bandeja"], env=env, timeout=10)
        check("abrir com --bandeja não mostra a janela", not ui())
        subprocess.run([EXE], env=env, timeout=10)
        check("abrir de novo mostra a mesma janela", bool(until(lambda: len(ui()) == 1, 3)) and app.poll() is None)
        if "--midia" in sys.argv:
            media_keys(check, log)
    finally:
        subprocess.run([EXE, "--sair"], env=env, timeout=10)
        try:
            app.wait(8)
        except subprocess.TimeoutExpired:
            app.kill()
            check("--sair encerra o app", False)
        time.sleep(2.5)
        check("fechar o app não reabre o player", not edge())
    print(log.read_text(encoding="utf-8"))
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
