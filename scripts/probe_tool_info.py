#!/usr/bin/env python3
"""Probe `0x71 SPP_GET_TOOL_INFO` on a Divoom MiniToo.

`0x72` (set) is already mapped — see docs/protocol-spec.md §6:

    0x72 [type, on, args...]      0=stopwatch 1=scoreboard 2=noise 3=countdown

`0x71 [tool]` is the read-back side. A control client needs it to show the
current state of a running stopwatch / countdown instead of guessing.

SAFETY: the device has its own speaker and ignores phone-side muting. This
script hard-mutes first (`0x08 00`, verified through `0x09`) and only ever
*starts* a countdown far longer than the probe window, so it never completes
and never reaches the end-of-countdown beep. Scoreboard and noise detection are
never started — they beep continuously until told to stop.

Usage:
    python3 scripts/probe_tool_info.py            # query all 8 tool slots
    python3 scripts/probe_tool_info.py --state    # also test live state changes
"""

from __future__ import annotations

import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import minitoo  # noqa: E402

CMD_GET_TOOL_INFO = 0x71
CMD_SET_TOOL_INFO = 0x72

TOOL_NAMES = {
    0: "stopwatch",
    1: "scoreboard",
    2: "noise",
    3: "countdown",
}

DEFAULT_TARGET = "Divoom MiniToo-Audio-Conv"


def describe(frame: dict) -> str:
    data = frame.get("data") or b""
    return (
        f"cmd=0x{frame.get('acked_cmd', 0):02x} "
        f"status=0x{frame.get('status', 0):02x} "
        f"data={data.hex() or '-'} ({len(data)}B)"
    )


def query(client: minitoo.SPPClient, tool: int, wait: float = 1.8) -> dict | None:
    """Send `0x71 [tool]` and return the matching ACK frame, if any."""
    client.send_frame(CMD_GET_TOOL_INFO, bytes([tool]))
    deadline = time.monotonic() + wait
    while time.monotonic() < deadline:
        frame = client.wait_frame(
            lambda f: f.get("acked_cmd") == CMD_GET_TOOL_INFO, timeout=deadline - time.monotonic()
        )
        if frame is not None:
            return frame
    return None


def mute(client: minitoo.SPPClient) -> bool:
    client.send_frame(minitoo.CMD_SET_VOL, bytes([0]))
    time.sleep(0.4)
    client.send_frame(minitoo.CMD_GET_VOL)
    frame = client.wait_frame(lambda f: f.get("acked_cmd") == minitoo.CMD_GET_VOL, timeout=2.0)
    silent = frame is not None and (frame.get("data") or b"") == b"\x00"
    print(f"mute: {describe(frame) if frame else 'no readback'} -> {'SILENT' if silent else 'NOT SILENT'}")
    return silent


def set_tool(client: minitoo.SPPClient, payload: bytes, wait: float = 0.8) -> dict | None:
    client.send_frame(CMD_SET_TOOL_INFO, payload)
    return client.wait_frame(lambda f: f.get("acked_cmd") == CMD_SET_TOOL_INFO, timeout=wait)


def scan_all(client: minitoo.SPPClient) -> None:
    print("\n== 0x71 read-back for every tool slot ==")
    for tool in range(8):
        name = TOOL_NAMES.get(tool, "(unmapped)")
        frame = query(client, tool)
        print(f"  tool {tool} {name:<12} -> {describe(frame) if frame else 'no reply'}")


def scan_state(client: minitoo.SPPClient) -> None:
    print("\n== does 0x71 reflect a running stopwatch? ==")
    idle = query(client, 0)
    print(f"  idle         -> {describe(idle) if idle else 'no reply'}")
    ack = set_tool(client, bytes([0, 1]))
    print(f"  start ack    -> {describe(ack) if ack else 'no reply'}")
    time.sleep(2.0)
    frame = query(client, 0)
    print(f"  after ~2s    -> {describe(frame) if frame else 'no reply'}")
    set_tool(client, bytes([0, 0]))
    print("  stopped")

    print("\n== does 0x71 reflect a running countdown? ==")
    # 3600s: far longer than this probe, so it never reaches the end beep.
    ack = set_tool(client, bytes([3, 1, 0x10, 0x0E]))  # 0x0E10 = 3600
    print(f"  start 3600s  -> {describe(ack) if ack else 'no reply'}")
    time.sleep(3.0)
    frame = query(client, 3)
    print(f"  after ~3s    -> {describe(frame) if frame else 'no reply'}")
    set_tool(client, bytes([3, 0]))
    print("  stopped")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--target", default=DEFAULT_TARGET)
    parser.add_argument("--channel", type=int, default=1)
    parser.add_argument("--state", action="store_true", help="also exercise stopwatch/countdown state changes")
    parser.add_argument("--no-mute", action="store_true", help="skip the safety mute (not recommended)")
    args = parser.parse_args()

    client = minitoo.SPPClient(args.target, args.channel)
    try:
        print(client.ready_line)
        if not args.no_mute and not mute(client):
            print("ABORT: could not confirm the speaker is silent")
            return 2
        scan_all(client)
        if args.state:
            scan_state(client)
        print("\n== stray frames ==")
        for frame in client.drain_frames(0.5):
            print(f"  {describe(frame)}")
    finally:
        client.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
