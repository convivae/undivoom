#!/usr/bin/env python3
"""B3 time-plan (schedule) test - user-operated, visual confirmation required.

Protocol facts (App sources + captured connection sequence):

  * At sync (`BD 2B 00`) the device pushes `TimePlan/GetPlan` - it asks the client
    for the plan.
  * The client answers with `TimePlan/ListCount {ListCount, PlanID, TimePlanUpdateTime}`
    followed by `TimePlan/SendOneByOne` per item
    (`WifiPlannerModel`: `ListId`, `PlanItemClockId`, `PlanItemCycle`, `PlanItemFileId`,
    `PlanItemType`, `PlanItemStart`, `PlanItemEnd`, `PlanItemVoiceStatus`).
  * `BluePlannerModel.getTimeStamp("HH:MM")` shows `PlanItemStart` / `PlanItemEnd` are
    **epoch seconds** of that time today.
  * `PlanItemCycle` is a list of 7 `{"Week": bool}` entries (`BluePlannerModel.getDateCycleBean`).
  * The App's real connect payload was `TimePlan/ListCount {ListCount:0, PlanID:0,
    TimePlanUpdateTime:0}` - i.e. no plans.

The test schedules ONE plan `--delay` seconds ahead that switches the device to a
*different* clock face (so the switch is visible), waits for the trigger, and then
removes the plan again and restores the original "no plans" state.

    python3 scripts/test_timeplan.py --take-over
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

CMD_GET_TIME_MANAGE_CTRL = 0x57

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "timeplan-test.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

PLAN_ID = 1

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("--delay", type=float, default=120.0, help="seconds until the plan triggers")
ap.add_argument("--plan-clock-id", type=int, default=1084, help="clock the plan switches to")
ap.add_argument("--plan-type", type=int, default=0, help="PlanItemType (App default is 0)")
ap.add_argument("--restore-clock-id", type=int, default=996)
ap.add_argument("--no-cleanup", action="store_true")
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
            say("   <- " + describe(frame))
            if (frame.get("json") or {}).get("Command") == "Channel/DeviceGetMyClock":
                # The device needs the clock list before it can resolve a real clock id
                # (verified in experiment 13). A plan that switches to clock 1084 must be
                # able to resolve it at trigger time, so answer every request.
                say("   -> answering Channel/DeviceGetMyClock with the real clock list")
                client.send_json({"Command": "Channel/DeviceGetMyClock",
                                  "ClockList": json.loads(CLOCK_LIST.read_text())})
                for extra in client.drain_frames(0.8):
                    say("   <- " + describe(extra))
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
    client.send_json({"Command": "Channel/SetClockSelectId", "ClockId": args.restore_clock_id})
    client.drain_frames(1.5)


def clear_plan(client: SPPClient) -> None:
    client.send_json({"Command": "TimePlan/Close", "PlanID": PLAN_ID})
    drain(client, 1.5, "TimePlan/Close")
    client.send_json({"Command": "TimePlan/ListCount", "ListCount": 0, "PlanID": 0,
                      "TimePlanUpdateTime": 0})
    drain(client, 1.5, "TimePlan/ListCount 0")


if args.take_over:
    cmd = ["adb"] + (["-s", args.serial] if args.serial else []) + ["shell", "svc", "bluetooth", "disable"]
    out = subprocess.run(cmd, capture_output=True, text=True)
    say(f"phone bluetooth disabled: {(out.stdout or out.stderr).strip()[:80]}")
    time.sleep(4.0)

client = SPPClient("MiniToo")
try:
    say("STEP 1 sync - device should push TimePlan/GetPlan")
    client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
    drain(client, 3.0, "sync")

    say("STEP 2 read probe 0x57 SPP_GET_TIME_MANAGE_CTRL [0] (App sends this at connect)")
    client.send_frame(CMD_GET_TIME_MANAGE_CTRL, bytes([0]))
    drain(client, 2.5, "0x57")

    say("STEP 3 baseline: TimePlan/ListCount 0 (the App's current state)")
    client.send_json({"Command": "TimePlan/ListCount", "ListCount": 0, "PlanID": 0,
                      "TimePlanUpdateTime": 0})
    drain(client, 2.0, "ListCount 0")

    now = int(time.time())
    start = now + int(args.delay)
    end = start + 60
    trigger_local = datetime.datetime.fromtimestamp(start).strftime("%H:%M:%S")
    say(f"STEP 4 schedule one plan: clock {args.plan_clock_id} at {trigger_local} "
        f"(epoch {start}..{end}), type {args.plan_type}")
    client.send_json({"Command": "TimePlan/ListCount", "ListCount": 1, "PlanID": PLAN_ID,
                      "TimePlanUpdateTime": now})
    drain(client, 1.5, "ListCount 1")
    client.send_json({
        "Command": "TimePlan/SendOneByOne",
        "ListId": 0,
        "PlanItemClockId": args.plan_clock_id,
        "PlanItemCycle": [{"Week": True} for _ in range(7)],
        "PlanItemFileId": "",
        "PlanItemType": args.plan_type,
        "PlanItemName": "test",
        "PlanItemPlayMode": 0,
        "PlanItemStart": start,
        "PlanItemEnd": end,
        "PlanItemVoiceStatus": 0,
    })
    drain(client, 2.5, "SendOneByOne")

    wait = start - time.time() + 20
    say(f"STEP 5 waiting {wait:.0f}s for the trigger at {trigger_local}  <<< watch the device")
    time.sleep(max(wait, 5.0))
    say("STEP 6 trigger window passed - checking for a clock-id push")
    drain(client, 2.0, "post-trigger")

    if not args.no_cleanup:
        say("STEP 7 removing the plan and restoring the 'no plans' state")
        clear_plan(client)
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    log.close()
