#!/usr/bin/env python3
"""Capture-window helper for the phone's HCI snoop log.

Workflow per feature:

    python3 scripts/hci_capture.py mark          # remember where the log is now
    ... drive the app with Maestro ...
    python3 scripts/hci_capture.py dump          # decode only what happened since

`mark` pulls the log and stores the number of btsnoop records seen so far;
`dump` pulls it again and decodes MiniToo frames from that record onwards, so a
feature's traffic is not mixed with the connection handshake or earlier work.

If the log rotated in between (the current file is smaller than at mark time) the
whole file is decoded instead.
"""
from __future__ import annotations

import argparse
import json
import struct
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from btsnoop_spp import acl_reassembler, parse_rfcomm, read_records, rfcomm_payload  # noqa: E402
from minitoo import CMD_CHECK, CMD_JSON, StreamFrameParser  # noqa: E402

# Android/Qualcomm stacks name the snoop log differently between builds; try both.
# `btsnoop_hci.log` is the AOSP name, `btsnooz_hci.log` the Qualcomm/step-OS one.
DEVICE_LOGS = (
    "/data/misc/bluetooth/logs/btsnoop_hci.log",
    "/data/misc/bluetooth/logs/btsnooz_hci.log",
)
ROOT = Path(__file__).resolve().parent.parent
WORK = ROOT / ".build" / "hci"
MARK = WORK / "mark.json"
PULLED = WORK / "current.log"


def adb(*args: str) -> str:
    out = subprocess.run(["adb", *args], capture_output=True, text=True)
    return (out.stdout or out.stderr).strip()


def pull() -> Path:
    """Pull whichever snoop log exists. Always replaces the local copy."""
    WORK.mkdir(parents=True, exist_ok=True)
    serial = adb("get-serialno").strip()
    for remote in DEVICE_LOGS:
        if PULLED.exists():
            PULLED.unlink()
        result = subprocess.run(["adb", "-s", serial, "pull", remote, str(PULLED)],
                                capture_output=True, text=True)
        if result.returncode == 0 and PULLED.exists():
            return PULLED
    raise SystemExit(f"could not pull any of {DEVICE_LOGS}")


def count_records(path: Path) -> int:
    return sum(1 for _ in read_records(path))


def describe(frame: dict) -> str:
    if frame["cmd"] == CMD_JSON and "json" in frame:
        return "JSON " + json.dumps(frame["json"], ensure_ascii=False)
    if frame["cmd"] == CMD_CHECK:
        data = frame.get("data", b"")
        return f"ACK cmd=0x{frame['acked_cmd']:02X} status=0x{frame['status']:02X} data={data.hex()}"
    return f"cmd=0x{frame['cmd']:02X} payload={frame['payload'].hex()}"


def decode(path: Path, start_record: int) -> list[dict]:
    feed = acl_reassembler()
    parsers: dict[tuple[int, int], StreamFrameParser] = {}
    out: list[dict] = []
    for index, (flags, ts, packet) in enumerate(read_records(path)):
        if index < start_record:
            continue
        if not packet or packet[0] != 0x02 or len(packet) < 5:
            continue
        direction = 1 if flags & 0x01 else 0
        handle_flags = struct.unpack_from("<H", packet, 1)[0]
        handle = handle_flags & 0x0FFF
        pb = (handle_flags >> 12) & 0x03
        acl_len = struct.unpack_from("<H", packet, 3)[0]
        acl = packet[5:5 + acl_len]
        for cid, sdu in feed(direction, handle, pb, acl):
            if cid < 0x0040:
                continue
            parsed = parse_rfcomm(sdu)
            if not parsed:
                continue
            dlci, control, raw = parsed
            if dlci == 0:
                continue
            payload = rfcomm_payload(control, raw)
            if payload is None:
                continue
            parser = parsers.setdefault((direction, dlci), StreamFrameParser())
            for frame in parser.feed(payload):
                out.append({
                    "record": index,
                    "dir": "APP->DEV" if direction == 0 else "DEV->APP",
                    "cmd": frame["cmd"],
                    "text": describe(frame),
                    "json": frame.get("json"),
                    "payload": frame.get("payload", b"").hex(),
                })
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("action", choices=["mark", "dump", "all"])
    ap.add_argument("--json", type=Path, default=None, help="write decoded frames as JSON")
    ap.add_argument("--quiet", action="store_true", help="only print the frame count")
    args = ap.parse_args()

    path = pull()
    records = count_records(path)

    if args.action == "mark":
        MARK.write_text(json.dumps({"records": records, "size": path.stat().st_size}))
        print(f"marked at record {records} ({path.stat().st_size} bytes)")
        raise SystemExit(0)

    start = 0
    rotated = False
    if MARK.exists():
        mark = json.loads(MARK.read_text())
        start = mark["records"]
        if path.stat().st_size < mark["size"]:
            rotated = True
            start = 0

    frames = decode(path, start)
    if rotated:
        print("note: log rotated since the mark - decoding the whole file")
    print(f"records={records} from={start} frames={len(frames)}")
    if not args.quiet:
        for frame in frames:
            print(f"[{frame['record']:>5}] {frame['dir']} {frame['text']}")
    if args.json:
        args.json.write_text(json.dumps(frames, ensure_ascii=False, indent=1))
        print(f"wrote {args.json}")


if __name__ == "__main__":
    main()
