"""Gera icon.svg e icon.ico do Spotron (desenho próprio, a partir de um esboço do dono do projeto).

    python src-tauri/icons/gerar.py        (na raiz do repositório; usa `npx tauri icon`)

"S" cuja ponta se desfaz em barras de sinal: os cortes afinam da ponta para o corpo da letra. O ponto
branco é o da curva do equalizador. Em 16 e 24 px os quatro cortes se misturam: vai um desenho com dois.
"""
import struct
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
GREEN, BLACK = "#1bd96a", "#16181c"  # --color-brand e --surface-1 do tema escuro
S = "M668 262C616 214 566 200 504 200C392 200 312 252 312 338C312 432 400 462 512 478C654 498 742 548 742 664C742 776 652 830 532 830C424 830 330 800 280 742"
# (x, largura, inclinação, arco)
FULL = [(326, 56, 8, 66), (428, 42, 4, 66), (526, 31, -2, 66), (616, 22, -10, 66)]
SMALL = [(352, 74, 6, 50), (516, 60, -2, 50)]


def svg(cuts, stroke=146, dot=50):
    cut = "".join(
        f'\n    <path stroke-width="{w}" d="M{x + b} 640Q{x - b} 810 {x + b} 980" transform="rotate({a} {x} 810)"/>' for x, w, a, b in cuts)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <!-- Gerado por gerar.py -->
  <rect x="16" y="16" width="992" height="992" rx="228" fill="{BLACK}"/>
  <path d="{S}" fill="none" stroke="{GREEN}" stroke-width="{stroke}" stroke-linecap="round"/>
  <g fill="none" stroke="{BLACK}">{cut}
  </g>
  <circle cx="664" cy="260" r="{dot}" fill="#fff"/>
</svg>
'''


def layers(source, out):
    subprocess.run(["npx", "tauri", "icon", str(source), "-o", str(out)], shell=True, check=True, capture_output=True)
    b = (out / "icon.ico").read_bytes()
    res = {}
    for i in range(struct.unpack_from("<H", b, 4)[0]):
        head = b[6 + 16 * i:22 + 16 * i]
        size, off = struct.unpack_from("<II", head, 8)
        res[head[0] or 256] = (head[:8], b[off:off + size])
    return res


def main():
    (HERE / "icon.svg").write_text(svg(FULL), encoding="utf-8", newline="\n")
    with tempfile.TemporaryDirectory() as t:
        small = Path(t) / "small.svg"
        small.write_text(svg(SMALL, 160, 62), encoding="utf-8")
        ico = layers(HERE / "icon.svg", Path(t) / "a")
        ico.update({k: v for k, v in layers(small, Path(t) / "b").items() if k <= 24})
    off = 6 + 16 * len(ico)
    heads, data = b"", b""
    for _, (head, img) in sorted(ico.items()):
        heads += head + struct.pack("<II", len(img), off + len(data))
        data += img
    (HERE / "icon.ico").write_bytes(struct.pack("<HHH", 0, 1, len(ico)) + heads + data)
    print("icon.ico:", sorted(ico), "px")


if __name__ == "__main__":
    main()
