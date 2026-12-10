#!/usr/bin/env python3
"""Leave the tomato timer page and get back to a clock face.

After `Tomato/Start {TomatoId}` the device switches its internal clock id to 2
(`BD 2A 02000000`, experiment 22) and then ignores `Channel/SetClockSelectId`.
The App has no explicit "exit tomato" command - leaving is normally done by
selecting a clock - so this script tries a series of exits and reports which one
produces the `BD 2A <clockId>` push that signals a successful clock switch.

Attempts, in order (each is logged; the script stops as soon as the device pushes
`BD 2A` with the target clock id):

  1. `Tomato/Delete {TomatoId}` for the test item written by `test_tomato.py`
  2. `Tomato/FocusDone {TomatoId, StartTime:0}`
  3. `Channel/ResetClock {ClockId}` + `Channel/SetClockSelectId {ClockId}`
  4. `0x45 SPP_SET_BOX_MODE` with `LIGHT_MODE.CLOCK (0)`
  5. `0x9F` + `BD 2B 00` + clock list + `Channel/SetClockSelectId {ClockId}`
  6. full 36-frame App connection sequence (`scripts/app_connect_seq.json`)

    python3 scripts/tomato_exit.py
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
    CMD_SET_BOX_MODE,
    EXT_GET_DEVICE_INFO,
    SPPClient,
)

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "tomato-exit.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"
APP_SEQ = ROOT / "scripts" / "app_connect_seq.json"

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--test-tomato-id", type=int, default=999001)
ap.add_argument("--hold", type=float, default=4.0, help="seconds to watch after each attempt")
args = ap.parse_args()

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


def clock_id_push(frames: list[dict]) -> int | None:
    for frame in frames:
        data = frame.get("data") or b""
        if frame.get("acked_cmd") == 0xBD and data[:1] == b"\x2a" and len(data) >= 5:
            return int.from_bytes(data[1:5], "little")
    return None


def sync_clock_list(client: SPPClient) -> None:
    client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
    frames = client.drain_frames(3.0)
    if any((f.get("json") or {}).get("Command") == "Channel/DeviceGetMyClock" for f in frames):
        client.send_json({"Command": "Channel/DeviceGetMyClock",
                          "ClockList": json.loads(CLOCK_LIST.read_text())})
        client.drain_frames(1.0)


def attempt(client: SPPClient, label: str, action) -> bool:
    say(f"ATTEMPT {label}  <<< watch the device")
    action()
    frames = client.drain_frames(2.5)
    for frame in frames:
        say("   <- " + describe(frame))
    pushed = clock_id_push(frames)
    if pushed is not None:
        say(f"   clock id push -> {pushed}" + ("  MATCH" if pushed == args.clock_id else ""))
    time.sleep(args.hold)
    return pushed == args.clock_id


client = SPPClient("MiniToo")
try:
    say(f"target clock id = {args.clock_id}")

    def a1() -> None:
        client.send_json({"Command": "Tomato/Delete", "TomatoId": args.test_tomato_id})

    def a2() -> None:
        client.send_json({"Command": "Tomato/FocusDone",
                          "TomatoId": args.test_tomato_id, "StartTime": 0})

    def a3() -> None:
        client.send_json({"Command": "Channel/ResetClock", "ClockId": args.clock_id})
        client.drain_frames(1.0)
        sync_clock_list(client)
        client.send_json({"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id})

    def a4() -> None:
        client.send_frame(CMD_SET_BOX_MODE, bytes([0, 0, 0, 0, 0, 0]))

    def a5() -> None:
        client.send_frame(CMD_HOT_PAUSE_FILE_SEND, b"")
        time.sleep(0.3)
        sync_clock_list(client)
        client.send_json({"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id})

    def a6() -> None:
        if not APP_SEQ.exists():
            say("   (scripts/app_connect_seq.json missing, skipping)")
            return
        for frame in json.loads(APP_SEQ.read_text()):
            cmd = frame["cmd"]
            payload = bytes.fromhex(frame["payload"])
            client.send_frame(cmd, payload)
            time.sleep(0.15)
            client.drain_frames(0.2)

    attempts = [
        ("1 Tomato/Delete test item", a1),
        ("2 Tomato/FocusDone", a2),
        ("3 ResetClock + SetClockSelectId", a3),
        ("4 0x45 box mode CLOCK", a4),
        ("5 0x9F + sync + SetClockSelectId", a5),
        ("6 full App connection sequence", a6),
    ]

    done = False
    for label, action in attempts:
        if attempt(client, label, action):
            say(f"SUCCESS: attempt '{label}' switched the device to clock {args.clock_id}")
            done = True
            break
    if not done:
        say("no attempt produced a matching BD 2A clock-id push")
        say("if the device is still on the tomato page, a power cycle is the remaining option")
finally:
    client.close()
    log.close()
