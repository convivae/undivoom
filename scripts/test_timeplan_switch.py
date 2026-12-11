#!/usr/bin/env python3
"""B3 time plan: does the device evaluate a plan whose window is ALREADY active?

Two rounds showed the same thing: writing a plan makes the device briefly preview a
saved picture, but the plan never triggers at `PlanItemStart`.

This test removes timing from the equation. The window starts 60 s in the past and
lasts 5 minutes, so if the device evaluates plans at all it has to act immediately.
It then toggles the planner switch `0x57 SPP_GET_TIME_MANAGE_CTRL` (`1`, then `0`)
to find out whether the switch is what gates the trigger.

Total runtime ~35 s - glance at the device after each step.

    python3 scripts/test_timeplan_switch.py
"""
from __future__ import annotations

import argparse
import datetime
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import CMD_EXT, CMD_HOT_PAUSE_FILE_SEND, EXT_GET_DEVICE_INFO, SPPClient  # noqa: E402

CMD_GET_TIME_MANAGE_CTRL = 0x57
PLAN_ID = 1

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "timeplan-switch.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("--plan-clock-id", type=int, default=1084)
ap.add_argument("--plan-type", type=int, default=0, help="0 = clock, 1 = picture, 6 = popup")
ap.add_argument("--restore-clock-id", type=int, default=996)
ap.add_argument("--gap", type=float, default=8.0, help="seconds to wait after each step")
ap.add_argument("--no-cleanup", action="store_true")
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


def drain(client: SPPClient, wait: float, label: str, quiet: bool = False) -> list[dict]:
    frames = client.drain_frames(wait)
    if frames:
        for frame in frames:
            say("   <- " + describe(frame))
            if (frame.get("json") or {}).get("Command") == "Channel/DeviceGetMyClock":
                say("   -> answering Channel/DeviceGetMyClock")
                client.send_json({"Command": "Channel/DeviceGetMyClock",
                                  "ClockList": json.loads(CLOCK_LIST.read_text())})
                for extra in client.drain_frames(0.8):
                    say("   <- " + describe(extra))
    elif not quiet:
        say(f"   <- ({label}: no response)")
    return frames


def hold(client: SPPClient, seconds: float, label: str) -> None:
    """Listen for `seconds`, logging only real frames."""
    say(f"   ... {label}: listening {seconds:.0f}s  <<< glance at the device")
    deadline = time.time() + seconds
    while time.time() < deadline:
        drain(client, 1.5, "watch", quiet=True)


def restore_clock(client: SPPClient) -> None:
    client.send_frame(CMD_HOT_PAUSE_FILE_SEND, b"")
    time.sleep(0.3)
    client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
    drain(client, 3.0, "sync")
    client.send_json({"Command": "Channel/SetClockSelectId", "ClockId": args.restore_clock_id})
    drain(client, 1.5, "SetClockSelectId")


client = SPPClient("MiniToo")
try:
    say("STEP 1 sync + answer clock list")
    client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
    drain(client, 3.0, "sync")

    now = int(time.time())
    start = now - 60           # window already open
    end = now + 300            # and stays open for five minutes
    say(f"STEP 2 write a plan whose window is ALREADY ACTIVE "
        f"({datetime.datetime.fromtimestamp(start).strftime('%H:%M:%S')}.."
        f"{datetime.datetime.fromtimestamp(end).strftime('%H:%M:%S')}), "
        f"clock {args.plan_clock_id}, type {args.plan_type}")
    client.send_json({"Command": "TimePlan/ListCount", "ListCount": 1, "PlanID": PLAN_ID,
                      "TimePlanUpdateTime": now})
    drain(client, 0.8, "ListCount 1")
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
    drain(client, 1.0, "SendOneByOne")
    hold(client, args.gap, "plan written, nothing else sent")

    say("STEP 3 planner switch 0x57 [1]")
    client.send_frame(CMD_GET_TIME_MANAGE_CTRL, bytes([1]))
    drain(client, 1.0, "0x57 [1]")
    hold(client, args.gap, "after 0x57 [1]")

    say("STEP 4 planner switch 0x57 [0]")
    client.send_frame(CMD_GET_TIME_MANAGE_CTRL, bytes([0]))
    drain(client, 1.0, "0x57 [0]")
    hold(client, args.gap, "after 0x57 [0]")

    if not args.no_cleanup:
        say("STEP 5 cleanup: remove the plan, restore clock")
        client.send_json({"Command": "TimePlan/Close", "PlanID": PLAN_ID})
        drain(client, 1.0, "TimePlan/Close")
        client.send_json({"Command": "TimePlan/ListCount", "ListCount": 0, "PlanID": 0,
                          "TimePlanUpdateTime": 0})
        drain(client, 1.0, "ListCount 0")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    log.close()
