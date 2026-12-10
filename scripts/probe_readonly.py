#!/usr/bin/env python3
"""Read-only probes: device file info, user-define info, file versions.

All commands are `get*` variants taken from `SppProc$EXT_CMD_TYPE` / `SppProc$CMD_TYPE`:

  0x8E            user-define info (payload = index byte, `CmdManager` sends `{(byte) index}`)
  BD 15           SPP_SECOND_GET_USER_DEFINE_TIME (21)
  BD 28           SPP_SECOND_GET_DECODE_FILE_INFO (40)
  BD 29           SPP_SECOND_GET_NORMAL_FILE_INFO (41)
  BD 2D           SPP_SECOND_GET_FONT_INFO (45)
  BD 30           SPP_SECOND_GET_ZSTD_DECODE_FILE_INFO (48)
  BD 37           SPP_SECOND_GET_EZIP_DECODE_FILE_INFO (55)
  BD 38           SPP_SECOND_GET_EZIP_ROTATE_DECODE_FILE_INFO (56)
  BD 3A           SPP_SECOND_GET_JPEG_PIXEL_FILE_INFO (58)
  0x97            SPP_GET_FILE_VERSION (151), App sends `[0]`
  0x9B            SPP_SEND_HOT_FILE_LIST (155), replayed with the App's captured payload

Nothing here writes to the device; the clock face is restored at the end anyway.

    python3 scripts/probe_readonly.py
    python3 scripts/probe_readonly.py --only 1,10,12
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

CMD_USER_DEFINE_INFO = 0x8E
CMD_GET_FILE_VERSION = 0x97
CMD_HOT_FILE_LIST = 0x9B

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "probe-readonly.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

APP_HOT_FILE_PAYLOAD = bytes.fromhex("014e6f62021d844500")

STEPS: list[tuple[str, str, object]] = [
    ("0x8E user-define info index=0", "frame", (CMD_USER_DEFINE_INFO, bytes([0]))),
    ("0x8E user-define info index=1", "frame", (CMD_USER_DEFINE_INFO, bytes([1]))),
    ("BD 15 get user-define time", "frame", (CMD_EXT, bytes([0x15]))),
    ("BD 28 get decode file info", "frame", (CMD_EXT, bytes([0x28]))),
    ("BD 29 get normal file info", "frame", (CMD_EXT, bytes([0x29]))),
    ("BD 2D get font info", "frame", (CMD_EXT, bytes([0x2D]))),
    ("BD 30 get zstd decode file info", "frame", (CMD_EXT, bytes([0x30]))),
    ("BD 37 get ezip decode file info", "frame", (CMD_EXT, bytes([0x37]))),
    ("BD 38 get ezip rotate decode file info", "frame", (CMD_EXT, bytes([0x38]))),
    ("BD 3A get jpeg pixel file info", "frame", (CMD_EXT, bytes([0x3A]))),
    ("0x97 get file version [0]", "frame", (CMD_GET_FILE_VERSION, bytes([0]))),
    ("0x9B hot file list (App payload)", "frame", (CMD_HOT_FILE_LIST, APP_HOT_FILE_PAYLOAD)),
    ("Device/GetFileVersion FileType=0", "json",
     {"Command": "Device/GetFileVersion", "FileType": 0, "Version": 0, "androidClockId": 0}),
]

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("--only", help="comma separated step numbers (1-based)")
ap.add_argument("--wait", type=float, default=2.5, help="seconds to wait for a response")
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--no-restore", action="store_true")
args = ap.parse_args()

selected = list(range(1, len(STEPS) + 1))
if args.only:
    selected = [int(item) for item in args.only.split(",") if item.strip()]

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def describe(frame: dict) -> str:
    if "acked_cmd" in frame:
        text = f"ACK cmd=0x{frame['acked_cmd']:02X} status=0x{frame['status']:02X} data={frame['data'].hex()}"
        if frame.get("json"):
            text += " json=" + json.dumps(frame["json"], ensure_ascii=False)[:200]
        return text
    return f"frame cmd=0x{frame['cmd']:02X} payload={frame['payload'].hex()}"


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


client = SPPClient("MiniToo")
responded: list[int] = []
try:
    for number in selected:
        label, kind, payload = STEPS[number - 1]
        say(f"PROBE {number:02d} {label}")
        if kind == "json":
            client.send_json(payload)  # type: ignore[arg-type]
        else:
            cmd, data = payload  # type: ignore[misc]
            client.send_frame(cmd, data)
        frames = client.drain_frames(args.wait)
        if frames:
            responded.append(number)
            for frame in frames:
                say("   <- " + describe(frame))
        else:
            say("   <- (no response)")
    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
    say(f"probes with any device response: {responded or 'none'}")
finally:
    client.close()
    log.close()
