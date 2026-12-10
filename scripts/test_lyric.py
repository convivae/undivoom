#!/usr/bin/env python3
"""A1: exercise the Lyric/* command family on MiniToo.

Sequence: read the current config -> Lyric/Enter -> cycle Background values ->
restore -> cycle TextEffect values -> restore -> put the device back on a clock.

Every step prints a marker and waits so the display can be observed.
"""
from __future__ import annotations

import argparse
import datetime
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import (  # noqa: E402
    CMD_EXT,
    CMD_HOT_PAUSE_FILE_SEND,
    EXT_GET_DEVICE_INFO,
    SPPClient,
)

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "lyric-test.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--backgrounds", default="0,1,2,3,15,20", help="comma separated Background values")
ap.add_argument("--effects", default="0,1,2", help="comma separated TextEffect values")
ap.add_argument("--wait", type=float, default=6.0)
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--no-enter", action="store_true", help="skip Lyric/Enter")
ap.add_argument("--no-restore", action="store_true")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def drain(client: SPPClient, timeout: float = 1.5) -> list[dict]:
    frames = client.drain_frames(timeout)
    for f in frames:
        say(f"   <- {f['raw'].hex()[:120]} {json.dumps(f.get('json'), ensure_ascii=False) if f.get('json') else ''}")
    return frames


def get_config(client: SPPClient) -> dict:
    client.send_json({"Command": "Lyric/GetConfig"})
    for f in client.drain_frames(2.5):
        payload = f.get("json")
        if isinstance(payload, dict) and payload.get("Command") == "Lyric/GetConfig":
            return payload
    return {}


def restore_clock(client: SPPClient) -> None:
    client.send_frame(CMD_HOT_PAUSE_FILE_SEND, b"")
    time.sleep(0.3)
    client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
    frames = client.drain_frames(3.0)
    if any((f.get("json") or {}).get("Command") == "Channel/DeviceGetMyClock" for f in frames):
        client.send_json({"Command": "Channel/DeviceGetMyClock",
                          "ClockList": json.loads(CLOCK_LIST.read_text())})
        client.drain_frames(1.0)
    client.send_json({"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id})
    client.drain_frames(1.5)


client = SPPClient("MiniToo")
try:
    base = get_config(client)
    say(f"baseline Lyric/GetConfig: {json.dumps(base, ensure_ascii=False)}")
    base_bg = base.get("Background", 0)
    base_fx = base.get("TextEffect", 0)

    if not args.no_enter:
        client.send_json({"Command": "Lyric/Enter"})
        say("TEST 00 Lyric/Enter  <<< watch now")
        drain(client)
        time.sleep(args.wait)

    for i, bg in enumerate([int(x) for x in args.backgrounds.split(",") if x.strip()], 1):
        client.send_json({"Command": "Lyric/SetConfig", "Background": bg, "TextEffect": base_fx})
        say(f"TEST {i:02d} Background={bg} TextEffect={base_fx}  <<< watch now")
        drain(client, 1.0)
        time.sleep(args.wait)

    client.send_json({"Command": "Lyric/SetConfig", "Background": base_bg, "TextEffect": base_fx})
    say(f"restored Background={base_bg}; cycling TextEffect")
    drain(client, 1.0)
    time.sleep(args.wait)

    for i, fx in enumerate([int(x) for x in args.effects.split(",") if x.strip()], 1):
        client.send_json({"Command": "Lyric/SetConfig", "Background": base_bg, "TextEffect": fx})
        say(f"TEST FX{i:02d} TextEffect={fx}  <<< watch now")
        drain(client, 1.0)
        time.sleep(args.wait)

    client.send_json({"Command": "Lyric/SetConfig", "Background": base_bg, "TextEffect": base_fx})
    say(f"restored config: Background={base_bg} TextEffect={base_fx}")
    drain(client, 1.0)
    say(f"final Lyric/GetConfig: {json.dumps(get_config(client), ensure_ascii=False)}")

    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    log.close()
