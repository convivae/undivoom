#!/usr/bin/env python3
"""Verify which single step is required to leave the album slideshow state.

The device must already be in the image-cycling state. This script tears the
phone down (force-stop the app + disable Bluetooth) so the Mac owns the SPP
link, then sends exactly one test recipe and waits so the display can be
observed.

Tests:
    select  Channel/SetClockSelectId {ClockId} alone          (expected: no change)
    pause   0x9F (SPP_HOT_PAUSE_FILE_SEND) alone              (the open question)
    combo   0x9F followed by Channel/SetClockSelectId {ClockId} (known to work)
"""
from __future__ import annotations

import argparse
import datetime
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import CMD_HOT_PAUSE_FILE_SEND, SPPClient  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "minimal-recipe-verify.log"


def detect_serial() -> str | None:
    out = subprocess.run(["adb", "devices"], capture_output=True, text=True).stdout
    for line in out.splitlines()[1:]:
        parts = line.split()
        if len(parts) >= 2 and parts[1] == "device":
            return parts[0]
    return None


def teardown_phone(serial: str) -> None:
    print(f"[phone] force-stopping app and disabling Bluetooth on {serial}", flush=True)
    subprocess.run(["adb", "-s", serial, "shell", "am", "force-stop", "com.divoom.Divoom"],
                   capture_output=True)
    subprocess.run(["adb", "-s", serial, "shell", "svc", "bluetooth", "disable"],
                   capture_output=True)
    time.sleep(3)


ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--test", required=True, choices=["select", "pause", "combo"])
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--serial", default=None, help="adb serial (default: first attached device)")
ap.add_argument("--no-phone", action="store_true", help="skip the phone teardown")
ap.add_argument("--wait", type=float, default=6.0, help="seconds to watch after the test")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


select = {"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id}

say(f"=== verify start: test={args.test} clock_id={args.clock_id} ===")
if not args.no_phone:
    serial = args.serial or detect_serial()
    if serial is None:
        say("no adb device found; continuing without phone teardown")
    else:
        teardown_phone(serial)

client = SPPClient("MiniToo")
try:
    if args.test in ("pause", "combo"):
        wire = client.send_frame(CMD_HOT_PAUSE_FILE_SEND, b"")
        say(f"-> {wire.hex()} (0x9F hot pause file send)")
        print_frames = getattr(client, "drain_frames", None)
        if print_frames:
            for f in client.drain_frames(0.6):
                say(f"   rx {f['raw'].hex()[:80]}")
    if args.test in ("select", "combo"):
        wire = client.send_json(select)
        say(f"-> {wire.hex()} (Channel/SetClockSelectId {args.clock_id})")
        for f in client.drain_frames(1.0):
            say(f"   rx {f['raw'].hex()[:80]}")
    say(f"TEST {args.test} SENT  <<< watch the screen now")
    time.sleep(args.wait)
    say(f"=== verify done: test={args.test} ===")
finally:
    client.close()
    log.close()
