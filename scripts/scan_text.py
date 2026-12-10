#!/usr/bin/env python3
"""A3 text / scrolling scan (user-operated, visual confirmation required).

Source facts used here:

  * `Sys/SetPixelStyle` is in `HttpCommand.ServerAndBlueCommand` (device bound);
    fields `StyleId` (int) and `StylePixelImageId` (String) from
    `WifiSysSetPixelStyleRequest`.
  * `Sys/SetText` (`StartupText`) and `Sys/SetTextDirection` (`TextDirection`)
    are **not** in any device-bound array and their request classes are never
    referenced by the App - probed anyway, they are cheap and harmless.
  * `0x35 SPP_SCROLL` from `CmdManager.d3(mode, speed)` = `[0, mode, speed_lo, speed_hi]`.
    (The other `0x35` sender carries PixelBean pixel content and needs the
    `p027c4/h.java` encoder - not covered here.)
  * `Channel/GetOnOff` / `Channel/GetNightView` are device-bound readbacks from
    the WiFi light-settings screen; they are probed because MiniToo currently
    has **no programmable display-state readback**.

    python3 scripts/scan_text.py --take-over
    python3 scripts/scan_text.py --only 1,2,3 --hold 6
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

CMD_SCROLL = 0x35

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "text-scan.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"


def scroll(mode: int, speed: int) -> tuple[int, bytes]:
    return (CMD_SCROLL, bytes([0, mode & 0xFF, speed & 0xFF, (speed >> 8) & 0xFF]))


STEPS: list[tuple[str, str, object]] = [
    ("Sys/GetPixelStyleList 回读", "json", {"Command": "Sys/GetPixelStyleList"}),
    ("Channel/GetOnOff 回读（显示状态探针）", "json", {"Command": "Channel/GetOnOff"}),
    ("Channel/GetNightView 回读（夜间模式探针）", "json", {"Command": "Channel/GetNightView"}),
    ("Sys/SetPixelStyle StyleId=1", "json",
     {"Command": "Sys/SetPixelStyle", "StyleId": 1, "StylePixelImageId": ""}),
    ("Sys/SetPixelStyle StyleId=2", "json",
     {"Command": "Sys/SetPixelStyle", "StyleId": 2, "StylePixelImageId": ""}),
    ("Sys/SetText StartupText=测试文字", "json",
     {"Command": "Sys/SetText", "StartupText": "测试文字"}),
    ("Sys/SetTextDirection TextDirection=1", "json",
     {"Command": "Sys/SetTextDirection", "TextDirection": 1}),
    ("0x35 SPP_SCROLL mode=1 speed=100", "frame", scroll(1, 100)),
    ("0x35 SPP_SCROLL mode=0 speed=50", "frame", scroll(0, 50)),
    ("0x35 SPP_SCROLL mode=2 speed=200", "frame", scroll(2, 200)),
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
