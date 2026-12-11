#!/usr/bin/env python3
"""One-stop capture for Divoom App feature exploration.

Combines the three evidence sources that exist on this phone:

1. `logcat` - `Blue.SPPService: writeWifiJson {...}` gives the **complete JSON**
   the App sends (the SPP link and the Wi-Fi link share this payload), and
   `octopus.SppDecodeHolder` prints the device's raw replies.
2. HCI snoop (`/data/misc/bluetooth/logs/btsnoop*.log`) - exact AC→L2CAP→RFCOMM
   frames in both directions, i.e. the real TX bytes for binary commands.
3. ACK commands from either source tell which command id an App action used.

Usage:

    python3 scripts/capture.py clear            # start a clean window
    ... drive the app ...
    python3 scripts/capture.py dump             # JSON payloads + HCI frames
    python3 scripts/capture.py dump --hci-only  # only the binary frames
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from hci_capture import decode as hci_decode, pull as hci_pull  # noqa: E402

SECRETS = {"Token", "UserId", "DeviceId", "DevicePassword"}
JSON_MARKER = "writeWifiJson "
ROOT = Path(__file__).resolve().parent.parent
WORK = ROOT / ".build" / "capture"
STATE = WORK / "state.json"


def adb(*args: str) -> str:
    result = subprocess.run(["adb", *args], capture_output=True, text=True)
    return (result.stdout or "") + (result.stderr or "")


def json_payloads() -> list[dict]:
    out: list[dict] = []
    for line in adb("logcat", "-d").splitlines():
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


def device_replies() -> list[str]:
    """Raw device->app bytes the App itself logs (`octopus.SppDecodeHolder`)."""
    out: list[str] = []
    for line in adb("logcat", "-d").splitlines():
        if "octopus.SppDecodeHolder" not in line:
            continue
        text = line.split("SppDecodeHolder:", 1)[-1].strip()
        if text.startswith("read") or text.startswith("cmd_type"):
            out.append(text)
    return out


ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("action", choices=["clear", "dump"])
ap.add_argument("--hci-only", action="store_true")
ap.add_argument("--json-only", action="store_true")
args = ap.parse_args()

WORK.mkdir(parents=True, exist_ok=True)

if args.action == "clear":
    adb("logcat", "-c")
    path = hci_pull()
    records = sum(1 for _ in __import__("btsnoop_spp").read_records(path))
    STATE.write_text(json.dumps({"records": records, "size": path.stat().st_size}))
    print(f"cleared logcat; HCI marked at record {records}")
    raise SystemExit(0)

state = json.loads(STATE.read_text()) if STATE.exists() else {"records": 0, "size": 0}
payloads = [] if args.hci_only else json_payloads()
hci_frames = hci_decode(hci_pull(), state["records"])

if not args.json_only:
    print(f"=== JSON payloads ({len(payloads)}) ===")
    seen: set[str] = set()
    for obj in payloads:
        key = json.dumps(obj, sort_keys=True, ensure_ascii=False)
        if key in seen:
            continue
        seen.add(key)
        print(json.dumps(obj, ensure_ascii=False, sort_keys=True))
        print()

    replies = device_replies()
    if replies:
        print(f"=== device replies logged by the app ({len(replies)}) ===")
        for line in replies[-12:]:
            print(" ", line[:120])
        print()

print(f"=== HCI frames ({len(hci_frames)}) ===")
for frame in hci_frames:
    print(f"[{frame['record']:>5}] {frame['dir']} {frame['text'][:150]}")
