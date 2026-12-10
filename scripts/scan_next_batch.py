#!/usr/bin/env python3
"""Next real-device checks: screen orientation/mirror and a real GIF animation.

Stages:
    orientation  0xBD 0x23 (rotation 0..3) and 0xBD 0x24 (mirror 0/1), then restore
    gif          send a local GIF as a multi-frame 0x8B animation, then restore the clock

Both stages end by putting the device back on a clock face.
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
    EXT_SET_SCREEN_DIR,
    EXT_SET_SCREEN_MIRROR,
    SPPClient,
    build_0x8b_display_file,
    load_frames_128_rgb,
    probe_avg_frame_delay_ms,
)

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "next-batch.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--stage", required=True, choices=["orientation", "gif"])
ap.add_argument("--path", default=str(ROOT / "artifacts" / "test-media" / "test.gif"))
ap.add_argument("--frames", type=int, default=24)
ap.add_argument("--speed", default="auto")
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--wait", type=float, default=6.0)
ap.add_argument("--no-restore", action="store_true")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def restore_clock(client: SPPClient) -> None:
    client.send_frame(CMD_HOT_PAUSE_FILE_SEND, b"")
    time.sleep(0.3)
    client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
    frames = client.drain_frames(2.0)
    if any((f.get("json") or {}).get("Command") == "Channel/DeviceGetMyClock" for f in frames):
        ids = json.loads(CLOCK_LIST.read_text())
        client.send_json({"Command": "Channel/DeviceGetMyClock", "ClockList": ids})
        client.drain_frames(1.0)
    client.send_json({"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id})
    client.drain_frames(1.5)


client = SPPClient("MiniToo")
try:
    if args.stage == "orientation":
        say("orientation stage: querying current values first")
        for name, sub in (("rotation", EXT_SET_SCREEN_DIR), ("mirror", EXT_SET_SCREEN_MIRROR)):
            client.send_frame(CMD_EXT, bytes([sub, 0xFF]))
            rx = [f["raw"].hex() for f in client.drain_frames(1.0)]
            say(f"query {name} (0xFF) -> {rx or 'no response'}")
        steps = [
            ("rotation 1", EXT_SET_SCREEN_DIR, 1),
            ("rotation 2", EXT_SET_SCREEN_DIR, 2),
            ("rotation 3", EXT_SET_SCREEN_DIR, 3),
            ("rotation 0 (restore)", EXT_SET_SCREEN_DIR, 0),
            ("mirror 1", EXT_SET_SCREEN_MIRROR, 1),
            ("mirror 0 (restore)", EXT_SET_SCREEN_MIRROR, 0),
        ]
        for i, (label, sub, value) in enumerate(steps, 1):
            wire = client.send_frame(CMD_EXT, bytes([sub, value]))
            say(f"TEST {i:02d} {label} -> {wire.hex()}  <<< watch now")
            time.sleep(args.wait)
    else:
        path = Path(args.path)
        frames = load_frames_128_rgb(path, max_frames=min(args.frames, 255))
        speed = probe_avg_frame_delay_ms(path) if args.speed == "auto" else int(args.speed)
        df = build_0x8b_display_file(frames, speed_ms=speed or 100)
        say(
            f"gif stage: {path} frames={len(frames)} speed={speed or 100}ms "
            f"file={len(df)} bytes header={df[:10].hex()}"
        )
        client.send_0x8b_display(df)
        say("TEST 01 animation sent  <<< watch now")
        time.sleep(max(args.wait, 8.0))

    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    log.close()
