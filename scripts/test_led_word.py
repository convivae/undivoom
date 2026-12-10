#!/usr/bin/env python3
"""A1b/A3: exercise the LED-word text subsystem (0x86 text + 0x87 attributes).

Source (CmdManager):
    B1(String)  -> 0x86 payload [1, charCount, <UTF-16LE bytes>]
    C1(int)     -> 0x86 payload [0, value]
    K1(color)   -> 0x87 payload [5, r, g, b]
    L1(effect)  -> 0x87 payload [2, effect]
    M1(a,b,c,d) -> 0x87 payload [3, a, b, c, d]
    N1(size)    -> 0x87 payload [4, size]

Every step prints a marker and waits so the display can be observed.
"""
from __future__ import annotations

import argparse
import datetime
import json
import struct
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
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "led-word.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

CMD_LED_WORD = 0x86
CMD_WORD_ATTR = 0x87

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--text", default="HELLO")
ap.add_argument("--wait", type=float, default=6.0)
ap.add_argument("--repeat", type=int, default=2)
ap.add_argument("--gap", type=float, default=1.5)
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--no-restore", action="store_true")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def word_payload(text: str) -> bytes:
    raw = text.encode("utf-16-le")
    return bytes([1, len(text) & 0xFF]) + raw


def send_text(client: SPPClient, text: str) -> None:
    wire = client.send_frame(CMD_LED_WORD, word_payload(text))
    say(f"   -> 0x86 text {text!r} ({wire.hex()})")
    for f in client.drain_frames(0.6):
        say(f"   <- {f['raw'].hex()[:100]}")


def send_attr(client: SPPClient, payload: bytes, label: str) -> None:
    wire = client.send_frame(CMD_WORD_ATTR, payload)
    say(f"   -> 0x87 {label} ({wire.hex()})")
    for f in client.drain_frames(0.6):
        say(f"   <- {f['raw'].hex()[:100]}")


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


def repeat_text(client: SPPClient, text: str) -> None:
    for i in range(args.repeat):
        send_text(client, text)
        if i + 1 < args.repeat:
            time.sleep(args.gap)


client = SPPClient("MiniToo")
try:
    say("TEST 01 0x86 plain text (no attributes)  <<< watch now")
    repeat_text(client, args.text)
    time.sleep(args.wait)

    say("TEST 02 0x87 size=1 then text  <<< watch now")
    send_attr(client, bytes([4, 1]), "set32TextSize=1")
    repeat_text(client, args.text)
    time.sleep(args.wait)

    say("TEST 03 0x87 size=2 then text  <<< watch now")
    send_attr(client, bytes([4, 2]), "set32TextSize=2")
    repeat_text(client, args.text)
    time.sleep(args.wait)

    say("TEST 04 0x87 color red then text  <<< watch now")
    send_attr(client, bytes([5, 0xFF, 0x00, 0x00]), "set32TextColor=red")
    repeat_text(client, "RED")
    time.sleep(args.wait)

    say("TEST 05 0x87 effect=1 then text  <<< watch now")
    send_attr(client, bytes([2, 1]), "set32TextEffect=1")
    repeat_text(client, args.text)
    time.sleep(args.wait)

    say("TEST 06 0x86 mode [0,1] then text  <<< watch now")
    client.send_frame(CMD_LED_WORD, bytes([0, 1]))
    client.drain_frames(0.6)
    repeat_text(client, args.text)
    time.sleep(args.wait)

    say("TEST 07 Lyric/Enter then text  <<< watch now")
    client.send_json({"Command": "Lyric/Enter"})
    client.drain_frames(0.8)
    repeat_text(client, "LYRIC")
    time.sleep(args.wait)

    say("TEST 08 Led/SetText JSON  <<< watch now")
    client.send_json({"Command": "Led/SetText", "Text": "LED TEXT", "TextSpeed": 50})
    for f in client.drain_frames(1.0):
        say(f"   <- {f['raw'].hex()[:100]}")
    time.sleep(args.wait)

    say("restoring lyric config")
    client.send_json({"Command": "Lyric/SetConfig", "Background": 0, "TextEffect": 0})
    client.drain_frames(1.0)

    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    log.close()
