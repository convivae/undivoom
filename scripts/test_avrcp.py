#!/usr/bin/env python3
"""A1 native lyrics, step 1: see whether the device opens an AVRCP channel to us.

The device is the AVRCP Controller and normally opens an L2CAP channel (PSM
0x0017) to the phone, which answers with element attributes (attribute 1 =
current lyric line). This script keeps an SPP session open (so the baseband link
stays up), puts the device into lyric mode, and runs scripts/bin/avrcp_target
either listening for an incoming channel or opening an outgoing one.

Nothing is sent on the AVRCP channel yet - it only logs what arrives.
"""
from __future__ import annotations

import argparse
import datetime
import json
import subprocess
import sys
import threading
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
BRIDGE = ROOT / "scripts" / "bin" / "avrcp_target"
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "avrcp-test.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--mode", choices=["listen", "connect"], default="listen")
ap.add_argument("--device", default="MiniToo")
ap.add_argument("--psm", default="0x0017")
ap.add_argument("--wait", type=float, default=25.0)
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--no-lyric", action="store_true", help="do not send Lyric/Enter")
ap.add_argument("--play", type=Path, help="audio file to play during the wait window")
ap.add_argument("--music", action="store_true", help="play via Music.app (publishes Now Playing metadata)")
ap.add_argument("--no-restore", action="store_true")
args = ap.parse_args()

log = LOG.open("a")
received: list[str] = []


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def pump(stream, tag: str) -> None:
    for raw in stream:
        line = raw.rstrip("\n")
        if not line:
            continue
        say(f"[{tag}] {line}")
        if tag == "avrcp" and line.startswith("RX "):
            received.append(line[3:])


client = SPPClient("MiniToo")
say(f"SPP connected; starting AVRCP bridge mode={args.mode} psm={args.psm}")

cmd = [str(BRIDGE), "--psm", args.psm]
if args.mode == "connect":
    cmd += ["--connect", args.device]
bridge = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
threading.Thread(target=pump, args=(bridge.stdout, "avrcp"), daemon=True).start()
threading.Thread(target=pump, args=(bridge.stderr, "avrcp-err"), daemon=True).start()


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


try:
    if not args.no_lyric:
        client.send_json({"Command": "Lyric/Enter"})
        say("Lyric/Enter sent")
        client.drain_frames(1.0)
    if args.play:
        if args.music:
            script = f'tell application "Music" to play POSIX file "{args.play}"'
            say(f"starting Music.app playback of {args.play.name}")
            proc = subprocess.Popen(["osascript", "-e", script],
                                    stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        else:
            say(f"starting afplay of {args.play.name}")
            proc = subprocess.Popen(["afplay", str(args.play)],
                                    stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        time.sleep(1.0)
        err = proc.stderr.read() if proc.stderr else ""
        if err.strip():
            say(f"player stderr: {err.strip()[:200]}")
    say(f"waiting {args.wait}s for an AVRCP channel / frames")
    deadline = time.time() + args.wait
    while time.time() < deadline:
        time.sleep(0.5)
    say(f"AVRCP frames received: {len(received)}")
    for hexframe in received[:10]:
        say(f"   rx {hexframe[:120]}")
    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    try:
        bridge.terminate()
        bridge.wait(timeout=3)
    except Exception:
        bridge.kill()
    log.close()
