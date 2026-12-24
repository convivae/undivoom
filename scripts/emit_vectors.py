#!/usr/bin/env python3
"""Emit protocol vectors from the hardware-verified Python harness.

Reference side of the differential test. `scripts/diff_core.py` runs this and
`cargo run -p divoom-core --example emit_vectors` against identical inputs and
diffs the outputs. The Python path is the one that was confirmed on the device,
so any divergence means the Rust core would put different bytes on the wire.

Output format matches the Rust example:

    name<TAB>hex<TAB>deadbeef
    name<TAB>json<TAB>{"a":1}

Usage: python3 scripts/emit_vectors.py <input-dir>
"""

from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import minitoo  # noqa: E402

lines: list[str] = []


def push_hex(name: str, data: bytes) -> None:
    lines.append(f"{name}\thex\t{data.hex()}")


def push_json(name: str, value: dict) -> None:
    # Canonical form: sorted keys, compact separators, UTF-8 preserved — the same
    # shape serde_json produces for a BTreeMap-backed Value.
    lines.append(f"{name}\tjson\t{json.dumps(value, sort_keys=True, separators=(',', ':'), ensure_ascii=False)}")


def frame(cmd: int, payload: bytes = b"") -> bytes:
    return minitoo.encode_frame(cmd, payload)


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    input_dir = Path(sys.argv[1])

    # ---- raw frame encoding ------------------------------------------------
    push_hex("frame/0x09/empty", frame(0x09))
    push_hex("frame/0x08/zero", frame(0x08, b"\x00"))
    push_hex("frame/0x08/100", frame(0x08, bytes([100])))
    push_hex("frame/0xbd/34-00", frame(0xBD, b"\x34\x00"))
    push_hex("frame/0x8b/start-1234", frame(0x8B, struct.pack("<BI", 0x00, 1234)))
    push_hex(
        "frame/0x8b/chunk3-256",
        frame(0x8B, struct.pack("<BIH", 0x01, 20000, 3) + bytes(i % 251 for i in range(256))),
    )

    # ---- time sync (CmdManager.X0) ----------------------------------------
    # [year%100, year//100, month, day, hour, minute, second, weekday]
    push_hex("time/2026-12-11T14:00:00/fri", frame(0x18, bytes([26, 20, 12, 11, 14, 0, 0, 5])))

    # ---- power schedule (0x1F) --------------------------------------------
    def power(slot: int, enable: int, mode: int, hour: int, minute: int, mask: int) -> bytes:
        return frame(0x1F, bytes([0x01, slot, enable, mode, hour, minute, mask, 0, 0, 0]))

    push_hex("power/slot0-enable", power(0, 1, 0, 0, 0, 0x00))
    push_hex("power/slot0-disable", power(0, 0, 0, 0, 0, 0x00))
    push_hex("power/slot1-enable", power(1, 1, 0, 0, 0, 0x00))
    push_hex("power/slot2-enable", power(2, 1, 0, 0, 0, 0x00))
    push_hex("power/mon-fri-on", power(0, 1, 1, 0, 0, 0x22))
    push_hex("power/mon-fri-on-hour2", power(0, 1, 1, 2, 0, 0x22))
    push_hex("power/read", frame(0x1F, b"\x00"))

    # ---- tools (0x71 / 0x72) ----------------------------------------------
    for tool in range(8):
        push_hex(f"tool/query/{tool}", frame(0x71, bytes([tool])))
        if tool == 1:
            stop_payload = bytes([1, 0, 0, 0, 0, 0])
        elif tool == 3:
            stop_payload = bytes([3, 0, 0, 0])
        else:
            stop_payload = bytes([tool, 0x00])
        push_hex(f"tool/stop/{tool}", frame(0x72, stop_payload))
    # CmdManager.u3: [1, on, red:u16LE, blue:u16LE]
    push_hex("tool/scoreboard/7-250", frame(0x72, struct.pack("<BBHH", 1, 0, 7, 250)))
    # CmdManager.s3: [3, on, minutes, seconds]
    push_hex("tool/countdown/1m30s", frame(0x72, bytes([3, 1, 1, 30])))
    push_hex("tool/countdown/0m45s", frame(0x72, bytes([3, 1, 0, 45])))

    # ---- weather (0x5D, CmdManager.N2) ------------------------------------
    captured = bytes.fromhex(
        "ea070c0b0e002809040a0d0a0d0a0d090d0a0d0a040c040d040c0f0c0f0c0f0c0f0d0f0d"
        "060e060d060d0f0c0f0b0f0a0f0a0d0a060a040a04090f090d080d080d080d08040906080607"
        "0f060f070f070f070f07040706000000"
    )
    push_hex("weather/captured-roundtrip", frame(0x5D, captured))

    def weather(year: int, month: int, day: int, hour: int, minute: int, samples: list[tuple[int, int]]) -> bytes:
        body = bytearray(struct.pack("<HBBBBB", year, month, day, hour, minute, len(samples)))
        for value, icon in samples:
            body += bytes([value, icon])
        body += b"\x00\x00\x00"  # App allocates num.length + 10 but fills only 7 + num.length
        return frame(0x5D, bytes(body))

    push_hex("weather/synthetic-3", weather(2026, 1, 2, 3, 4, [(1, 2)] * 3))

    # ---- screen / clock / volume ------------------------------------------
    push_hex("screen/off", frame(0xBD, b"\x2f\x00"))
    push_hex("screen/on", frame(0xBD, b"\x2f\x01"))
    push_hex("screen/query", frame(0xBD, b"\x2f\x02"))
    push_hex("clock/read-id", frame(0xBD, b"\x2a"))
    push_hex("clock/device-info", frame(0xBD, b"\x2b\x00"))
    push_hex("clock/hot-pause", frame(0x9F))
    push_hex("volume/read", frame(0x09))
    push_hex("volume/set-0", frame(0x08, b"\x00"))
    push_hex("volume/mute", frame(0x08, b"\x00"))
    push_hex("server-file/start", frame(0xBE, b"\x00\x05\x00\x00\x00\x02id"))
    push_hex("server-file/chunk-0", frame(0xBE, b"\x01\x05\x00\x00\x00\x00\x00hello"))
    push_hex("mixer/on", frame(0x6A, b"\x00\x00\x01"))
    push_hex("mixer/off", frame(0x6A, b"\x00\x00\x00"))
    push_hex("games/enter", frame(0xA0, b"\x01\x01"))
    push_hex("games/leave", frame(0xA0, b"\x00\x00"))

    # ---- display file (0x8B) ----------------------------------------------
    raw = (input_dir / "frame.rgb").read_bytes()
    if len(raw) != minitoo.PANEL_W * minitoo.PANEL_H * 3:
        raise SystemExit(f"frame.rgb is {len(raw)} bytes, expected {minitoo.PANEL_W * minitoo.PANEL_H * 3}")
    display = minitoo.build_0x8b_display_file([raw], speed_ms=2000)
    push_hex("display/header", display[:10])
    push_hex("display/start", frame(0x8B, struct.pack("<BI", 0x00, len(display))))
    push_hex("display/pre-start", frame(0xBD, b"\x31"))
    chunks = [display[i : i + minitoo.CHUNK_SIZE] for i in range(0, len(display), minitoo.CHUNK_SIZE)]
    for index, chunk in enumerate(chunks):
        push_hex(
            f"display/chunk/{index}",
            frame(0x8B, struct.pack("<BIH", 0x01, len(display), index) + chunk),
        )
    push_hex("display/chunk-count", bytes([len(chunks)]))

    # ---- album photo (0x8F) -----------------------------------------------
    jpeg = (input_dir / "photo.jpg").read_bytes()
    header = struct.pack(">BBHBB", 0x1F, 1, 2000, minitoo.PANEL_H // 16, minitoo.PANEL_W // 16)
    header += struct.pack(">I", len(jpeg))
    photo = header + jpeg
    push_hex("photo/header", photo[:10])
    push_hex("photo/preamble", frame(0x8F, struct.pack("<BI", 0x00, len(photo))))
    pchunks = [photo[i : i + minitoo.CHUNK_SIZE] for i in range(0, len(photo), minitoo.CHUNK_SIZE)]
    for index, chunk in enumerate(pchunks):
        push_hex(
            f"photo/chunk/{index}",
            frame(0x8F, struct.pack("<BIH", 0x01, len(photo), index) + chunk),
        )
    push_hex("photo/chunk-count", bytes([len(pchunks)]))

    # ---- JSON commands -----------------------------------------------------
    sysconf = json.loads((Path(__file__).resolve().parent / "device_sys_conf.json").read_text())
    sysconf["Command"] = "Sys/SetConf"
    push_json("json/sysconf", sysconf)

    push_json(
        "json/timeplan/item-clock",
        {
            "Command": "TimePlan/SendOneByOne",
            "ListId": 0,
            "PlanItemType": 0,
            "PlanItemClockId": 1084,
            "PlanItemFileId": "",
            "PlanItemStart": 32400,
            "PlanItemEnd": 34200,
            "PlanItemCycle": [{"Week": 1}] * 7,
            "PlanItemVoiceStatus": 0,
            "PlanItemPlayMode": 0,
            "PlanItemName": "",
        },
    )
    push_json(
        "json/timeplan/listcount",
        {
            "Command": "TimePlan/ListCount",
            "ListCount": 2,
            "PlanID": 3297600,
            "TimePlanUpdateTime": 1796970113,
        },
    )
    push_json("json/timeplan/close", {"Command": "TimePlan/Close"})

    push_json(
        "json/alarm",
        {
            "Command": "Alarm/Set",
            "AlarmId": 4067382,
            "AlarmName": "Time",
            "AlarmTime": 1797033600,
            "Color": "/38A",
            "EarlyFlag": 1,
            "EnableFlag": 1,
            "ImageFileId": "group1/M00/13/EC/x.jpg",
            "LcdImageArray": ["", "", "", "", ""],
            "MusicInfo": "",
            "RecordFileId": "",
            "RepeatArray": [0, 1, 0, 0, 0, 1, 0],
            "SoundFm": 87.5,
            "SoundSystem": 8,
            "SoundType": 0,
            "UpdateTime": 1709714106,
            "Volume": 50,
        },
    )

    clock_ids = json.loads((Path(__file__).resolve().parent / "clock_list.json").read_text())
    push_json("json/clock-list", {"Command": "Channel/DeviceGetMyClock", "ClockList": clock_ids})
    push_json("json/select-clock", {"Command": "Channel/SetClockSelectId", "ClockId": 996})

    for line in sorted(lines):
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main())
