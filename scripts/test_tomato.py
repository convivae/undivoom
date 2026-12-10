#!/usr/bin/env python3
"""B2 tomato timer (focus timer) test - user-operated, visual confirmation required.

Protocol facts (App sources + captured connection sequence):

  * At sync (`BD 2B 00`) the device pushes `Tomato/GetList {FinishFlag}` - it asks the
    client for the tomato list.
  * The client answers with `Tomato/ListCount {ListCount:N}` followed by N
    `Tomato/SendOneByOne` items. The App's real payload at connect time was
    `ListCount:2` plus two items (`TomatoId`, `TomatoName`, `WorkTime`,
    `ShortRestTime`, `LongRestTime`, `SoundOnOff`, `SoundVolume`, `ImageFileId`, ...).
  * `Tomato/FocusAction {TomatoId, StartTime, EndTime, FocusTime}` starts a focus run,
    `Tomato/FocusDone {TomatoId, StartTime}` ends it.
  * `Tomato/Start {TomatoId}` (`TomatoModel.p(int)`) is what makes the device enter
    the tomato timer - without it the list write alone changes nothing on screen
    (experiment 22, first round).

The test writes ONE temporary item (`TomatoId 999001`, 1-minute work time, sound off)
and then restores the original two items replayed from `scripts/app_connect_seq.json`,
so the device ends up with the App's data again.

    python3 scripts/test_tomato.py --take-over
"""
from __future__ import annotations

import argparse
import datetime
import json
import subprocess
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

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "tomato-test.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"
APP_SEQ = ROOT / "scripts" / "app_connect_seq.json"

TEST_TOMATO_ID = 999001

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("--hold", type=float, default=8.0, help="seconds to watch each visual step")
ap.add_argument("--work-time", type=int, default=1, help="work minutes for the test item")
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--no-restore", action="store_true", help="do not replay the original tomato list")
ap.add_argument("--take-over", action="store_true",
                help="disable phone Bluetooth via adb first (device accepts one link)")
ap.add_argument("--serial", help="adb serial for --take-over")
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
            text += " json=" + json.dumps(frame["json"], ensure_ascii=False)[:220]
        return text
    return f"frame cmd=0x{frame['cmd']:02X} payload={frame['payload'].hex()}"


def drain(client: SPPClient, wait: float, label: str) -> list[dict]:
    frames = client.drain_frames(wait)
    if frames:
        for frame in frames:
            say(f"   <- {describe(frame)}")
    else:
        say(f"   <- ({label}: no response)")
    return frames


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


def original_tomato_frames() -> list[dict]:
    """The App's real Tomato/ListCount + SendOneByOne payloads from the captured sequence."""
    if not APP_SEQ.exists():
        return []
    out = []
    for frame in json.loads(APP_SEQ.read_text()):
        if frame.get("cmd") != 0x01:
            continue
        try:
            payload = json.loads(bytes.fromhex(frame["payload"]).decode("utf-8"))
        except Exception:
            continue
        if payload.get("Command", "").startswith("Tomato/"):
            out.append(payload)
    return out


if args.take_over:
    cmd = ["adb"] + (["-s", args.serial] if args.serial else []) + ["shell", "svc", "bluetooth", "disable"]
    out = subprocess.run(cmd, capture_output=True, text=True)
    say(f"phone bluetooth disabled: {(out.stdout or out.stderr).strip()[:80]}")
    time.sleep(4.0)

client = SPPClient("MiniToo")
try:
    say("STEP 1 sync (BD 2B 00) - device should push Tomato/GetList")
    client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
    drain(client, 3.0, "sync")

    say("STEP 2 read probe Tomato/GetFocusList {TomatoId:0}")
    client.send_json({"Command": "Tomato/GetFocusList", "TomatoId": 0})
    drain(client, 2.5, "GetFocusList")

    say(f"STEP 3 write one test item (TomatoId={TEST_TOMATO_ID}, work={args.work_time}min, sound off)"
        "  <<< watch the device")
    client.send_json({"Command": "Tomato/ListCount", "ListCount": 1})
    drain(client, 1.5, "ListCount")
    client.send_json({
        "Command": "Tomato/SendOneByOne",
        "TomatoId": TEST_TOMATO_ID,
        "TomatoName": "undivoom",
        "TomatoExplain": "",
        "WorkTime": args.work_time,
        "ShortRestTime": 1,
        "LongRestTime": 1,
        "EstimateTime": 0,
        "TargetDate": 0,
        "TimeCyclerType": 0,
        "FinishFlag": 0,
        "SoundOnOff": 0,
        "SoundSystem": 0,
        "SoundType": 0,
        "SoundVolume": 0,
        "SoundVoiceFileId": "",
        "ImageFileId": "",
    })
    drain(client, 2.5, "SendOneByOne")
    time.sleep(args.hold)

    start = int(time.time())
    say("STEP 4 Tomato/Start (enter the tomato timer for our item)  <<< watch the device")
    client.send_json({"Command": "Tomato/Start", "TomatoId": TEST_TOMATO_ID})
    drain(client, 2.5, "Start")
    time.sleep(args.hold)

    say("STEP 5 Tomato/FocusAction (start a focus run)  <<< watch the device")
    client.send_json({
        "Command": "Tomato/FocusAction",
        "TomatoId": TEST_TOMATO_ID,
        "StartTime": start,
        "EndTime": start + args.work_time * 60,
        "FocusTime": args.work_time,
    })
    drain(client, 2.5, "FocusAction")
    time.sleep(args.hold)

    say("STEP 6 Tomato/FocusDone (end the focus run)")
    client.send_json({"Command": "Tomato/FocusDone", "TomatoId": TEST_TOMATO_ID, "StartTime": start})
    drain(client, 2.5, "FocusDone")
    time.sleep(2.0)

    if not args.no_restore:
        originals = original_tomato_frames()
        if originals:
            say(f"STEP 7 restoring the App's tomato list ({len(originals)} frames)")
            for payload in originals:
                say("   -> " + json.dumps(payload, ensure_ascii=False)[:150])
                client.send_json(payload)
                drain(client, 1.5, "restore")
        else:
            say("STEP 7 skipped: scripts/app_connect_seq.json not found")

    say("restoring the clock face")
    restore_clock(client)
    say("restore done")
finally:
    client.close()
    log.close()
