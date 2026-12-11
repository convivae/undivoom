#!/usr/bin/env python3
"""Capture what the Divoom App actually sends, via logcat.

The HCI snoop log on this phone stops growing after a while (`persist.bluetooth.
btsnoopdefaultmode` reverts to `disabled`), but the App itself logs every
device-bound JSON payload:

    I Blue.SPPService: writeWifiJson {"Command":"Sys/SetConf",...}

`writeWifiJson` does not mean Wi-Fi: `bluetooth/r.java` encodes the same JSON for
the SPP link. For binary commands the App logs only sizes (`writePixel 8b 43`), so
use `hci_capture.py` when exact binary bytes matter.

Usage:

    python3 scripts/logcat_capture.py clear          # start a fresh window
    ... drive the app ...
    python3 scripts/logcat_capture.py dump           # show sanitised JSON payloads
    python3 scripts/logcat_capture.py dump --raw     # also show non-JSON send lines
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

SECRETS = {"Token", "UserId", "DeviceId", "DevicePassword"}
ROOT = Path(__file__).resolve().parent.parent
WORK = ROOT / ".build" / "logcat"

# Lines that describe an outgoing payload. `writeWifiJson` carries the JSON body;
# the others carry sizes or binary command names.
JSON_MARKER = "writeWifiJson "
WRITE_MARKERS = ("writePixel", "writeWifiJson", "Wifi 发出消息", "tmp len")


def adb(*args: str) -> str:
    result = subprocess.run(["adb", *args], capture_output=True, text=True)
    return (result.stdout or "") + (result.stderr or "")


def clear() -> None:
    adb("logcat", "-c")
    print("logcat cleared")


def grab() -> list[str]:
    return adb("logcat", "-d").splitlines()


def json_payloads(lines: list[str]) -> list[dict]:
    out: list[dict] = []
    for line in lines:
        if JSON_MARKER not in line:
            continue
        body = line.split(JSON_MARKER, 1)[1].strip()
        if not body.startswith("{"):
            continue
        try:
            obj = json.loads(body)
        except json.JSONDecodeError:
            continue
        out.append({k: v for k, v in obj.items() if k not in SECRETS})
    return out


ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("action", choices=["clear", "dump"])
ap.add_argument("--json", type=Path, default=None, help="write the payloads as a JSON array")
ap.add_argument("--raw", action="store_true", help="also print non-JSON send lines")
ap.add_argument("--tail", type=int, default=40, help="how many raw lines to show")
args = ap.parse_args()

if args.action == "clear":
    clear()
    raise SystemExit(0)

WORK.mkdir(parents=True, exist_ok=True)
lines = grab()
payloads = json_payloads(lines)

commands: dict[str, int] = {}
for obj in payloads:
    name = obj.get("Command", "?")
    commands[name] = commands.get(name, 0) + 1

print(f"logcat lines={len(lines)} json payloads={len(payloads)}")
for name, count in sorted(commands.items()):
    print(f"  {name} x{count}")
print()

seen: set[str] = set()
for obj in payloads:
    key = json.dumps(obj, sort_keys=True, ensure_ascii=False)
    if key in seen:
        continue
    seen.add(key)
    print(json.dumps(obj, ensure_ascii=False, sort_keys=True))
    print()

if args.raw:
    writes = [line for line in lines if any(m in line for m in WRITE_MARKERS) and JSON_MARKER not in line]
    print(f"--- raw send lines ({len(writes)}) ---")
    for line in writes[-args.tail:]:
        print(line.split(" Blue.SPPService: ")[-1][:200])

if args.json:
    args.json.write_text(json.dumps(payloads, ensure_ascii=False, indent=1))
    print(f"wrote {args.json}")
