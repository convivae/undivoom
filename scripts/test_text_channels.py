#!/usr/bin/env python3
"""A1b/A3: find a text channel that actually renders on MiniToo.

The lyric mode shows only a background because the App never pushes lyric text
(there is no .lrc parsing anywhere in the APK). These are the text channels the
App does have for Bluetooth devices:

    Danmaku/SendBlueText   {Text, TextColor}
    Danmaku/SetBlueConfig  {Background, Color, Speed, TextSize}
    Danmaku/SendFace       {Index}
    Voice/SendText         {Text, TextColor, Speed, Background, NickName}

Each step prints a marker and waits so the display can be observed.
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
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "text-channels.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--text", default="HELLO MINITOO")
ap.add_argument("--wait", type=float, default=6.0)
ap.add_argument("--repeat", type=int, default=3, help="times to resend the text per step")
ap.add_argument("--gap", type=float, default=1.5, help="seconds between repeats")
ap.add_argument("--speed", type=int, default=50)
ap.add_argument("--text-size", type=int, default=2)
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--no-restore", action="store_true")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def send(client: SPPClient, payload: dict, repeat: int = 1) -> None:
    for i in range(repeat):
        client.send_json(payload)
        for f in client.drain_frames(0.6):
            say(f"   <- {f['raw'].hex()[:100]} {json.dumps(f.get('json'), ensure_ascii=False) if f.get('json') else ''}")
        if i + 1 < repeat:
            time.sleep(args.gap)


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


STEPS = [
    ("01 Danmaku/SendBlueText (plain, like the App)",
     [{"Command": "Danmaku/SendBlueText", "Text": args.text}], args.repeat),
    ("02 Danmaku/SendBlueText + TextColor red",
     [{"Command": "Danmaku/SendBlueText", "Text": "RED TEXT", "TextColor": "#FF0000"}], args.repeat),
    ("03 Danmaku/SetBlueConfig then text",
     [{"Command": "Danmaku/SetBlueConfig", "Background": 0, "Color": "#FFFFFF",
       "Speed": args.speed, "TextSize": args.text_size},
      {"Command": "Danmaku/SendBlueText", "Text": "CONFIG TEST", "TextColor": "#00FF00"}], args.repeat),
    ("04 Danmaku/SendFace Index=0",
     [{"Command": "Danmaku/SendFace", "Index": 0}], 1),
    ("05 Lyric/Enter then text (text over lyric background?)",
     [{"Command": "Lyric/Enter"},
      {"Command": "Danmaku/SendBlueText", "Text": "LYRIC TEST", "TextColor": "#FFFFFF"}], args.repeat),
    ("06 Voice/SendText",
     [{"Command": "Voice/SendText", "Text": "VOICE TEXT", "TextColor": "#FFFF00",
       "Speed": args.speed, "Background": "", "NickName": ""}], 2),
]

client = SPPClient("MiniToo")
try:
    for label, payloads, repeat in STEPS:
        say(f"TEST {label}  <<< watch now")
        for payload in payloads:
            send(client, payload, repeat if payload.get("Text") else 1)
        time.sleep(args.wait)

    say("restoring lyric config to Background=0 TextEffect=0")
    client.send_json({"Command": "Lyric/SetConfig", "Background": 0, "TextEffect": 0})
    client.drain_frames(1.0)

    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    log.close()
