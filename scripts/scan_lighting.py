#!/usr/bin/env python3
"""A2 lighting / ambient-light scan (user-operated, visual confirmation required).

Every step is source-backed and non-destructive:

  * JSON writes use the field names from the App request classes
    (`WifiChannelSetAmbientLightRequest`, `WifiChannelSetRGBInfoRequest`,
    `SysSetLightFrontRequest`, `SysSetLightBackRequest`).
  * Binary writes use the payloads from `CmdManager`
    (`0x24 SPP_SYSTEM_TRY_COLOR` = [R,G,B]; `0x45 SPP_SET_BOX_MODE` = [mode, ...],
    mode values from `SppProc$LIGHT_MODE`: CLOCK 0, TEMPRETURE 1, COLOR_LIGHT 2,
    SPECIAL_LIGHT 3, SOUND_LIGHT 4, SOUND_USER 5, MUSIC 6).

Readback (`Channel/GetAmbientLight`, `Channel/GetRGBInfo`, `0x46`) already produced
no response on MiniToo, so each step is judged visually. The device is restored to
the clock face at the end.

    python3 scripts/scan_lighting.py --take-over
    python3 scripts/scan_lighting.py --only 1,5,7 --hold 6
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
    CMD_SET_BOX_MODE,
    EXT_GET_DEVICE_INFO,
    SPPClient,
)

CMD_SYSTEM_TRY_COLOR = 0x24

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "lighting-scan.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

STEPS: list[tuple[str, str, object]] = [
    ("Channel/SetAmbientLight 红 / 亮度100", "json",
     {"Command": "Channel/SetAmbientLight", "Brightness": 100, "Color": "#FF0000",
      "ColorCycle": 0, "EqOnOff": 0, "SelectEffect": 0}),
    ("Channel/SetRGBInfo 绿 / 亮度100 / 开", "json",
     {"Command": "Channel/SetRGBInfo", "OnOff": 1, "Brightness": 100, "Color": "#00FF00",
      "ColorCycle": 0, "KeyOnOff": 0, "SelectLightIndex": 0}),
    ("Sys/SetLightFront 亮度100", "json",
     {"Command": "Sys/SetLightFront", "Brightness": 100}),
    ("Sys/SetLightBack 亮度100", "json",
     {"Command": "Sys/SetLightBack", "Brightness": 100}),
    ("0x24 try-color 红", "frame", (CMD_SYSTEM_TRY_COLOR, bytes([255, 0, 0]))),
    ("0x24 try-color 蓝", "frame", (CMD_SYSTEM_TRY_COLOR, bytes([0, 0, 255]))),
    ("0x45 COLOR_LIGHT 红", "frame", (CMD_SET_BOX_MODE, bytes([2, 255, 0, 0, 100, 0]))),
    ("0x45 SPECIAL_LIGHT #0", "frame", (CMD_SET_BOX_MODE, bytes([3, 0]))),
    ("0x45 TEMPRETURE", "frame", (CMD_SET_BOX_MODE, bytes([1, 0, 0, 0, 0, 0]))),
    ("0x45 SOUND_LIGHT", "frame", (CMD_SET_BOX_MODE, bytes([4, 0, 0, 0, 0, 0]))),
    ("0x45 MUSIC", "frame", (CMD_SET_BOX_MODE, bytes([6, 0, 0, 0, 0, 0]))),
]

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("--hold", type=float, default=5.0, help="seconds to watch each step")
ap.add_argument("--only", help="comma separated step numbers (1-based)")
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--no-restore", action="store_true")
ap.add_argument("--take-over", action="store_true",
                help="disable phone Bluetooth via adb first (device accepts one link)")
ap.add_argument("--serial", help="adb serial for --take-over")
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
            text += " json=" + json.dumps(frame["json"], ensure_ascii=False)[:160]
        return text
    return f"frame cmd=0x{frame['cmd']:02X} payload={frame['payload'].hex()}"


def restore_clock(client: SPPClient) -> None:
    client.send_frame(CMD_SET_BOX_MODE, bytes([0, 0, 0, 0, 0, 0]))
    time.sleep(0.3)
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


if args.take_over:
    cmd = ["adb"] + (["-s", args.serial] if args.serial else []) + ["shell", "svc", "bluetooth", "disable"]
    out = subprocess.run(cmd, capture_output=True, text=True)
    say(f"phone bluetooth disabled: {(out.stdout or out.stderr).strip()[:80]}")
    time.sleep(4.0)

client = SPPClient("MiniToo")
responded: list[int] = []
try:
    for number in selected:
        label, kind, payload = STEPS[number - 1]
        say(f"TEST {number:02d} {label}  <<< watch the device")
        if kind == "json":
            client.send_json(payload)  # type: ignore[arg-type]
        else:
            cmd, data = payload  # type: ignore[misc]
            client.send_frame(cmd, data)
        frames = client.drain_frames(2.5)
        if frames:
            responded.append(number)
            for frame in frames:
                say("   <- " + describe(frame))
        else:
            say("   <- (no response)")
        time.sleep(args.hold)

    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
    say(f"steps with any device response: {responded or 'none'}")
finally:
    client.close()
    log.close()
