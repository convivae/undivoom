#!/usr/bin/env python3
"""Probe Sys/SetConf write semantics on MiniToo with read-back verification.

The device pushes its current configuration as Sys/DevUpdateConf after a
0xBD 0x2B device-info sync, so every write can be verified without looking at
the display. Each test restores the original values afterwards.
"""
from __future__ import annotations

import argparse
import datetime
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import CMD_EXT, EXT_GET_DEVICE_INFO, SPPClient  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "sys-config.log"

# Sys/DevUpdateConf (device -> app) -> Sys/SetConf (app -> device) field mapping.
PUSH_TO_SET = {
    "Time24Flag": "Time24Flag",
    "TemperatureMode": "TemperatureMode",
    "DateFormat": "DateFormat",
    "NotificationSound": "NotificationSound",
    "OnOffVolume": "OnOffVolume",
    "BluetoothAutoConnect": "BluetoothAutoConnect",
    "AutoPowerOff": "AutoPowerOff",
    "LTime": "LockScreenTime",
    "SProt": "ScreenProtection",
    "Language": "Language",
}

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--field", default="TemperatureMode", help="push field to flip")
ap.add_argument("--no-restore", action="store_true")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def read_config(client: SPPClient) -> dict:
    client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
    for frame in client.drain_frames(2.5):
        payload = frame.get("json")
        if isinstance(payload, dict) and payload.get("Command") == "Sys/DevUpdateConf":
            return payload
    return {}


def diff(before: dict, after: dict) -> dict:
    keys = set(before) | set(after)
    return {k: (before.get(k), after.get(k)) for k in sorted(keys) if before.get(k) != after.get(k)}


client = SPPClient("MiniToo")
try:
    base = read_config(client)
    say(f"baseline Sys/DevUpdateConf: {json.dumps(base, ensure_ascii=False)}")
    if not base:
        say("no Sys/DevUpdateConf push; aborting")
        raise SystemExit(1)

    set_field = PUSH_TO_SET.get(args.field, args.field)
    original = base.get(args.field)
    flipped = 0 if original else 1
    full = {set_name: base[push_name] for push_name, set_name in PUSH_TO_SET.items() if push_name in base}
    full[set_field] = flipped

    say(f"TEST A: full known config with {set_field}={flipped} (was {original})")
    client.send_json({"Command": "Sys/SetConf", **full})
    time.sleep(1.5)
    after_a = read_config(client)
    say(f"  after A: {json.dumps(after_a, ensure_ascii=False)}")
    say(f"  diff A: {json.dumps(diff(base, after_a), ensure_ascii=False)}")

    say(f"TEST B: single-field payload {set_field}={original}")
    client.send_json({"Command": "Sys/SetConf", set_field: original})
    time.sleep(1.5)
    after_b = read_config(client)
    say(f"  after B: {json.dumps(after_b, ensure_ascii=False)}")
    say(f"  diff B vs baseline: {json.dumps(diff(base, after_b), ensure_ascii=False)}")

    if not args.no_restore and after_b != base:
        say("config drifted from baseline; restoring all known fields")
        restore = {set_name: base[push_name] for push_name, set_name in PUSH_TO_SET.items() if push_name in base}
        client.send_json({"Command": "Sys/SetConf", **restore})
        time.sleep(1.5)
        final = read_config(client)
        say(f"  after restore: {json.dumps(final, ensure_ascii=False)}")
        say(f"  diff vs baseline: {json.dumps(diff(base, final), ensure_ascii=False)}")
    else:
        say("no restore needed")
    say("done")
finally:
    client.close()
    log.close()
