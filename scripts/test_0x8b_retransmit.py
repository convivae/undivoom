#!/usr/bin/env python3
"""Try to make the device ask for a 0x8B chunk retransmission.

The retransmission path (ACK data[0] == 0x01 + u16LE chunk index) has never
been triggered by the device, so this script injects faults on purpose:
skip a chunk, corrupt a chunk, send a chunk out of order, or burst with no
pacing. It reports what the device asked for and restores the clock face.
"""
from __future__ import annotations

import argparse
import datetime
import json
import random
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import (  # noqa: E402
    CMD_EXT,
    CMD_HOT_PAUSE_FILE_SEND,
    EXT_GET_DEVICE_INFO,
    SPPClient,
    build_0x8b_display_file,
)

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "retransmit-test.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--index", type=int, default=50, help="chunk index to fault")
ap.add_argument("--pacing", type=float, default=10.0)
ap.add_argument("--settle", type=float, default=6.0)
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--only", choices=["skip", "corrupt", "reorder", "burst"], default=None)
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
    frames = client.drain_frames(3.0)
    if any((f.get("json") or {}).get("Command") == "Channel/DeviceGetMyClock" for f in frames):
        client.send_json({"Command": "Channel/DeviceGetMyClock",
                          "ClockList": json.loads(CLOCK_LIST.read_text())})
        client.drain_frames(1.0)
    client.send_json({"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id})
    client.drain_frames(1.5)


# One 128x128 frame of incompressible noise (seeded for reproducibility), so the
# transfer has enough chunks for a fault to be meaningful.
frame = random.Random(20261210).randbytes(128 * 128 * 3)
display_file = build_0x8b_display_file([frame], speed_ms=100)
say(f"display file: {len(display_file)} bytes")

tests = [args.only] if args.only else ["skip", "corrupt", "reorder", "burst"]
client = SPPClient("MiniToo")
try:
    for mode in tests:
        say(f"=== TEST {mode} (index={args.index}, pacing={0.0 if mode == 'burst' else args.pacing} ms) ===")
        fault = None if mode == "burst" else {"mode": mode, "index": args.index}
        state = client.send_0x8b_display(
            display_file,
            pacing_ms=0.0 if mode == "burst" else args.pacing,
            settle_s=args.settle,
            fault=fault,
        )
        say(
            f"RESULT {mode}: chunks={state['chunks']} writes={state['sent_chunks']} "
            f"fault={state['fault']} retransmit_requests={state['retransmit_requests']} "
            f"device_pacing={state['device_pacing_ms']}"
        )
        time.sleep(2.0)
    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    log.close()
