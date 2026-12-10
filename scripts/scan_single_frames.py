#!/usr/bin/env python3
"""Test each captured app-connect frame in isolation to find the clock-restore command.

Before every test the device is pushed back into a reproducible non-clock state
(Channel/SetConfig with the gallery display flag enabled), then exactly one frame
from scripts/app_connect_seq.json is sent. Watch the device and note which TEST
index turns the display back into a clock face.
"""
from __future__ import annotations

import argparse
import datetime
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import SPPClient  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
SEQ = ROOT / "scripts" / "app_connect_seq.json"
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "single-frame-scan.log"

BAD_STATE = {
    "Command": "Channel/SetConfig",
    "ChannelIndex": 0,
    "ClockId": 0,
    "ClockTime": 0,
    "GalleryShowTimeFlag": 1,
    "GalleryTime": 10,
    "SingleGalleyTime": 5,
    "LcdStartupChannel": 0,
    "RotationFlag": 0,
    "StartUpClockId": 1086,
    "StartUpClockOnOff": 0,
    "LcdIndex": 0,
    "LcdIndependence": 0,
    "PageIndex": 0,
    "ParentClockId": 0,
    "ParentItemId": "",
}

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--settle", type=float, default=2.0, help="seconds to wait after entering the bad state")
ap.add_argument("--wait", type=float, default=3.5, help="seconds to watch after each single frame")
ap.add_argument("--only", default="", help="comma-separated 1-based TEST numbers to run (default: all)")
ap.add_argument("--no-restore", action="store_true", help="skip the full replay at the end")
args = ap.parse_args()

all_frames = json.loads(SEQ.read_text())
if args.only:
    wanted = {int(x) for x in args.only.split(",") if x.strip()}
    frames = [(i, f) for i, f in enumerate(all_frames, 1) if i in wanted]
else:
    frames = list(enumerate(all_frames, 1))
log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


client = SPPClient("MiniToo")
try:
    say(f"scan start: {len(frames)} tests (settle={args.settle}s wait={args.wait}s)")
    for i, frame in frames:
        client.send_json(BAD_STATE)
        time.sleep(args.settle)
        client.send_frame(frame["cmd"], bytes.fromhex(frame["payload"]))
        say(f"TEST {i:02d} cmd=0x{frame['cmd']:02x} len={len(frame['payload']) // 2}  <<< watch now")
        time.sleep(args.wait)
    if not args.no_restore:
        say("scan finished; replaying full sequence to restore the clock")
        for frame in all_frames:
            client.send_frame(frame["cmd"], bytes.fromhex(frame["payload"]))
            time.sleep(0.06)
        time.sleep(2.0)
        say("full replay done")
finally:
    client.close()
    log.close()
