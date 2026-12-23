"""Spike do Soloist: sinal no CamillaDSP do Sintron, controle pela Web API e pelo WebSocket local."""
import asyncio
import json
import sys
import time
from pathlib import Path

import websockets

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "fase0" / "api"))
import api  # noqa: E402

NAME = "Sintron Soloist"


async def camilla(*cmds):
    async with websockets.connect("ws://127.0.0.1:12340") as ws:
        out = {}
        for c in cmds:
            await ws.send(json.dumps(c))
            out[c] = json.loads(await ws.recv())[c]["value"]
        return out


async def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    try:
        print("CamillaDSP:", await camilla("GetState", "GetCaptureSignalRms", "GetCaptureRate", "GetClippedSamples"))
    except OSError:
        print("CamillaDSP: Sintron fechado (sem DSP)")
    async with websockets.connect("ws://127.0.0.1:12350") as ws:
        events = []

        async def state():
            await ws.send(json.dumps({"type": "command", "command": "get_state"}))
            while True:
                m = json.loads(await asyncio.wait_for(ws.recv(), 6))
                events.append(m.get("type"))
                if m.get("type") == "playback_state":
                    return m
                if m.get("type") == "error":
                    print("  erro:", m)

        async def local(name, **kw):
            t0 = time.perf_counter()
            await ws.send(json.dumps({"type": "command", "command": name, **kw}))
            await asyncio.sleep(1.2)
            s = await state()
            print(f"  WS {name} {kw or ''} -> {s['status']}, pos {s['position']['position_ms'] // 1000}s")

        s = await state()
        print("Soloist:", s["status"], s["audio_quality"], "| campos do item:", sorted((s.get("item") or {}).keys()))
        t = api.ensure_token()
        st, d, _ = api.call(t, "GET", "/me/player/devices")
        dev = next((x for x in d["devices"] if x["name"] == NAME), None)
        print("Web API vê o dispositivo:", bool(dev), "| restrito:", dev and dev["is_restricted"], "| ativo:", dev and dev["is_active"])
        if dev:
            for m, p in (("PUT", "/me/player/pause"), ("PUT", "/me/player/play")):
                code = api.call(t, m, p, {"device_id": dev["id"]})[0]
                await asyncio.sleep(1.5)
                print(f"  Web API {p} -> HTTP {code}, Soloist {(await state())['status']}")
        await local("pause")
        await local("play")
        await local("seek", position_ms=30000)
        await ws.send(json.dumps({"type": "command", "command": "get_queue", "limit": 3}))
        for _ in range(8):
            m = json.loads(await asyncio.wait_for(ws.recv(), 6))
            if m.get("type") in ("queue_changed", "queue"):
                print("  fila local:", json.dumps(m, ensure_ascii=False)[:300])
                break
        print("eventos vistos:", sorted(set(filter(None, events))))


asyncio.run(main())
