#!/usr/bin/env python3
"""Find a minimal recipe that leaves the album/slideshow state on MiniToo.

The device must already be in the image-cycling state. Each test sends a small
"stop" candidate followed by Channel/SetClockSelectId, then waits so the display
can be observed. The full app connect sequence is replayed at the end as a
fallback that is known to work.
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
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "cycling-combo-scan.log"

SELECT = {"Command": "Channel/SetClockSelectId", "ClockId": 996}
SET_CONFIG_OFF = {
    "Command": "Channel/SetConfig",
    "ChannelIndex": 0,
    "ClockId": 0,
    "ClockTime": 0,
    "GalleryShowTimeFlag": -1,
    "GalleryTime": 0,
    "SingleGalleyTime": -1,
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

# Each entry: (label, [steps]) where a step is ("frame", cmd, payload) or ("json", object)
COMBOS: list[tuple[str, list[tuple]]] = [
    ("0x9F (hot pause file send) + select", [("frame", 0x9F, b""), ("json", SELECT)]),
    ("SetConfig gallery-off + select", [("json", SET_CONFIG_OFF), ("json", SELECT)]),
    ("BD 25 00 (clear sys cfg) + select", [("frame", 0xBD, b"\x25\x00"), ("json", SELECT)]),
    ("BD 33 00 (light effect ctrl) + select", [("frame", 0xBD, b"\x33\x00"), ("json", SELECT)]),
    ("0x1F 00 (power on/off info) + select", [("frame", 0x1F, b"\x00"), ("json", SELECT)]),
    ("0x57 00 (time manage ctrl) + select", [("frame", 0x57, b"\x00"), ("json", SELECT)]),
    ("0x1A (stop send gif) + select", [("frame", 0x1A, b""), ("json", SELECT)]),
    ("0x8F 02 (stop send picture) + select", [("frame", 0x8F, b"\x02"), ("json", SELECT)]),
    ("0x6E 00 (exit LED movie) + select", [("frame", 0x6E, b"\x00"), ("json", SELECT)]),
]

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--wait", type=float, default=5.0, help="seconds to watch after each combo")
ap.add_argument("--gap", type=float, default=0.35, help="delay between the steps of one combo")
ap.add_argument("--only", default="", help="comma-separated 1-based TEST numbers to run")
ap.add_argument("--no-restore", action="store_true", help="skip the final full replay")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


client = SPPClient("MiniToo")
try:
    say(f"cycling-combo scan start: {len(COMBOS)} combos (device must be cycling)")
    for i, (label, steps) in enumerate(COMBOS, 1):
        if args.only and i not in {int(x) for x in args.only.split(",") if x.strip()}:
            continue
        for kind, a, b in ((s[0], s[1], s[2]) for s in steps):
            if kind == "frame":
                client.send_frame(a, b)
            else:
                client.send_json(a)
            time.sleep(args.gap)
        say(f"TEST {i:02d} {label}  <<< watch now")
        time.sleep(args.wait)
    if not args.no_restore:
        frames = json.loads(SEQ.read_text())
        say(f"replaying full app connect sequence ({len(frames)} frames)")
        for frame in frames:
            client.send_frame(frame["cmd"], bytes.fromhex(frame["payload"]))
            time.sleep(0.06)
        time.sleep(2.0)
        say("full replay done")
finally:
    client.close()
    log.close()
