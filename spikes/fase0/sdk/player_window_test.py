"""Teste do player escondido: janelas sempre fora da tela e player que volta sozinho se fechar.

    ..\\.venv\\Scripts\\python.exe player_window_test.py           (Edge direto)
    ..\\.venv\\Scripts\\python.exe player_window_test.py --troca   (imita o Edge que abre outro processo e sai)

Abre o sintron.exe de release com um perfil de player novo (LOCALAPPDATA temporário) e o login real.
Não toca música. Feche o Sintron antes de rodar.
"""
import ctypes
import json
import os
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes as w
from pathlib import Path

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
    finally:
        ps(f"[void](Get-Process -Id {app.pid}).CloseMainWindow()")
        try:
            app.wait(8)
        except subprocess.TimeoutExpired:
            app.kill()
        time.sleep(2.5)
        check("fechar o app não reabre o player", not edge())
    print(log.read_text(encoding="utf-8"))
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
