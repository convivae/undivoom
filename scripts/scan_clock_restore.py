#!/usr/bin/env python3
"""Try clock-restore candidates against a reproducible non-clock display state.

Before every test the device is pushed back into the same non-clock state
(Channel/SetConfig with the gallery display flag enabled), then one candidate is
sent. Watch the device and note which TEST index brings back a clock face.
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
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "clock-restore-scan.log"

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

CANDIDATES: list[tuple[str, dict]] = [
    ("ResetClock 996", {"Command": "Channel/ResetClock", "ClockId": 996}),
    ("ResetClock 1084", {"Command": "Channel/ResetClock", "ClockId": 1084}),
    ("ResetClock 993", {"Command": "Channel/ResetClock", "ClockId": 993}),
    ("SetClockSelectId 996", {"Command": "Channel/SetClockSelectId", "ClockId": 996}),
    (
        "SetConfig clock=996 gallery off",
        {
            "Command": "Channel/SetConfig",
            **BASE,
            "ClockId": 996,
            "GalleryShowTimeFlag": -1,
            "GalleryTime": 0,
            "SingleGalleyTime": -1,
        },
    ),
    (
        "SetConfig gallery off then ResetClock 996",
        None,  # handled as a two-step candidate below
    ),
]

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--settle", type=float, default=2.0, help="seconds to wait after entering the bad state")
ap.add_argument("--wait", type=float, default=4.0, help="seconds to watch after each candidate")
ap.add_argument("--only", default="", help="comma-separated 1-based TEST numbers to run (default: all)")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


client = SPPClient("MiniToo")
try:
    say(f"clock-restore scan start: {len(CANDIDATES)} candidates")
    for i, (label, payload) in enumerate(CANDIDATES, 1):
        if args.only and i not in {int(x) for x in args.only.split(",") if x.strip()}:
            continue
        client.send_json(BAD_STATE)
        time.sleep(args.settle)
        if payload is None:
            client.send_json(
                {
                    "Command": "Channel/SetConfig",
                    **BASE,
                    "GalleryShowTimeFlag": -1,
                    "GalleryTime": 0,
                    "SingleGalleyTime": -1,
                }
            )
            time.sleep(0.4)
            client.send_json({"Command": "Channel/ResetClock", "ClockId": 996})
        else:
            client.send_json(payload)
        say(f"TEST {i:02d} {label}  <<< watch now")
        time.sleep(args.wait)
    say("scan finished")
finally:
    client.close()
    log.close()
