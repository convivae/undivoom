#!/usr/bin/env python3
"""Confirm which single JSON command leaves the gallery/no-signal state.

Each test re-enters the reproducible non-clock state (Channel/SetConfig with the
gallery display flag enabled) and then sends exactly one candidate. Watch the
device and note which TEST index brings back a clock face.
"""
from __future__ import annotations

import argparse
import datetime
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import SPPClient  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "clock-restore-confirm.log"

BASE = {
    "ChannelIndex": 0,
    "ClockId": 0,
    "ClockTime": 0,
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

BAD_STATE = {
    "Command": "Channel/SetConfig",
    **BASE,
    "GalleryShowTimeFlag": 1,
    "GalleryTime": 10,
    "SingleGalleyTime": 5,
}

TESTS: list[tuple[str, dict]] = [
    ("Channel/SetClockSelectId 996 (expect: clock)", {"Command": "Channel/SetClockSelectId", "ClockId": 996}),
    ("Channel/SetClockSelectId 1084 (expect: clock)", {"Command": "Channel/SetClockSelectId", "ClockId": 1084}),
    ("Channel/SetClockSelectId 993 (expect: clock)", {"Command": "Channel/SetClockSelectId", "ClockId": 993}),
    ("Channel/ResetClock 996 (control)", {"Command": "Channel/ResetClock", "ClockId": 996}),
]

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--settle", type=float, default=2.0)
ap.add_argument("--wait", type=float, default=5.0)
ap.add_argument("--only", default="")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


client = SPPClient("MiniToo")
try:
    say("confirm scan start")
    for i, (label, payload) in enumerate(TESTS, 1):
        if args.only and i not in {int(x) for x in args.only.split(",") if x.strip()}:
            continue
        client.send_json(BAD_STATE)
        time.sleep(args.settle)
        client.send_json(payload)
        say(f"TEST {i:02d} {label}  <<< watch now")
        time.sleep(args.wait)
    say("confirm scan finished (device left in the last tested state)")
finally:
    client.close()
    log.close()
