#!/usr/bin/env python3
"""B3 time plan over the Bluetooth path: 0x56 SPP_SET_TIME_MANAGE_INFO.

Reverse engineered from `BluePlannerModel.setTimeManageInfo()` -> `CmdManager.O2(Q2.p, PixelBean)`
-> `p027c4.h` (`l(header)` + `o(true)` + `s(...)` + `g(pixelBean)` + `d(bytes, cmd)`).

Header (10 bytes), one frame per plan item:

    [item count, item index, start hour, start minute, end hour, end minute,
     0, voice flag, play mode, cycle mask]

There is **no clock id**: a plan item shows an 11x33 pixel image during its time
window (a "time table" picture), which is why the JSON `TimePlan/*` path with
`PlanItemClockId` never triggered (experiment 23).

Pixel payload (`p027c4.h.a()`): every frame is 363 bytes (11 wide x 33 tall, one
byte per pixel, palette index in the **high** nibble) and is packed to 182 bytes
by combining the high nibbles of neighbouring pixels:

    out[j] = (p[i] >> 4) | ((p[i+1] >> 4) << 4)      # i = 2j
    out[181] = p[362] >> 4                            # odd tail

Framing (`p027c4.h.e()`, used because `rowCnt == 11`): the payload is split into
182-byte chunks and every frame carries the header **plus all chunks sent so far**
(cumulative), so a single 363-byte image produces exactly one frame.

    python3 scripts/plan_0x56.py --pattern palette --start-delay 60 --duration 120
"""
from __future__ import annotations

import argparse
import datetime
import json
import math
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import SPPClient, encode_frame  # noqa: E402

CMD_SET_TIME_MANAGE_INFO = 0x56
CMD_GET_TIME_MANAGE_CTRL = 0x57

IMG_W = 11
IMG_H = 33
IMG_PIXELS = IMG_W * IMG_H  # 363
PACKED_LEN = 182

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "plan-0x56.log"


# ---------------------------------------------------------------- pixel image
def make_image(pattern: str) -> bytes:
    """Return 363 bytes, one per pixel, palette index in the high nibble."""
    pixels = [0] * IMG_PIXELS

    if pattern == "palette":
        # 16 horizontal stripes, one per palette index (learn the palette).
        for index in range(IMG_PIXELS):
            row = index // IMG_W
            pixels[index] = min(15, (row * 16) // IMG_H)
    elif pattern.startswith("solid:"):
        value = int(pattern.split(":", 1)[1]) & 0x0F
        pixels = [value] * IMG_PIXELS
    elif pattern == "checker":
        for index in range(IMG_PIXELS):
            row, col = divmod(index, IMG_W)
            pixels[index] = (row + col) % 2
    elif pattern == "border":
        for index in range(IMG_PIXELS):
            row, col = divmod(index, IMG_W)
            edge = row in (0, IMG_H - 1) or col in (0, IMG_W - 1)
            pixels[index] = 1 if edge else 0
    elif pattern == "cross":
        for index in range(IMG_PIXELS):
            row, col = divmod(index, IMG_W)
            pixels[index] = 1 if (row == IMG_H // 2 or col == IMG_W // 2) else 0
    else:
        raise SystemExit(f"unknown pattern {pattern!r}")

    return bytes((value & 0x0F) << 4 for value in pixels)


def pack_frame(frame: bytes) -> bytes:
    """`p027c4.h.a()`: 363 pixel bytes -> 182 packed bytes."""
    if len(frame) < IMG_PIXELS:
        raise ValueError(f"frame too short: {len(frame)} < {IMG_PIXELS}")
    out = bytearray(PACKED_LEN)
    j = 0
    for i in range(0, IMG_PIXELS, 2):
        if i == IMG_PIXELS - 1:
            out[j] = (frame[i] & 0xFF) >> 4
        else:
            out[j] = (((frame[i] & 0xFF) >> 4) | (((frame[i + 1] & 0xFF) >> 4) << 4)) & 0xFF
        j += 1
    return bytes(out)


def build_frames(header: bytes, payload: bytes, chunk: int = PACKED_LEN) -> list[bytes]:
    """`p027c4.h.e()`: cumulative framing, header in front of every frame."""
    count = math.ceil(len(payload) / chunk)
    frames: list[bytes] = []
    accumulated = b""
    offset = 0
    for index in range(count):
        size = chunk if index != count - 1 else len(payload) - chunk * index
        with_header = accumulated + header  # I.b(previous, header)
        accumulated = with_header + payload[offset:offset + size]
        offset += size
        frames.append(accumulated)
    return frames


def build_item(count: int, index: int, start: datetime.datetime, end: datetime.datetime,
               voice: int, play_mode: int, cycle_mask: int, frames_363: list[bytes]) -> list[bytes]:
    header = bytes([
        count & 0xFF, index & 0xFF,
        start.hour & 0xFF, start.minute & 0xFF,
        end.hour & 0xFF, end.minute & 0xFF,
        0,
        1 if voice else 0,
        play_mode & 0xFF,
        cycle_mask & 0xFF,
    ])
    payload = b"".join(pack_frame(frame) for frame in frames_363)
    return build_frames(header, payload)


# ---------------------------------------------------------------- CLI
ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("--pattern", default="palette",
                help="palette | solid:N | checker | border | cross")
ap.add_argument("--start-delay", type=float, default=60.0, help="seconds until the window opens")
ap.add_argument("--duration", type=float, default=120.0, help="window length in seconds")
ap.add_argument("--cycle-mask", type=int, default=127, help="hex2To10 mask (127 = every day)")
ap.add_argument("--play-mode", type=int, default=0)
ap.add_argument("--voice", type=int, default=0)
ap.add_argument("--count", type=int, default=1, help="item count in the header")
ap.add_argument("--index", type=int, default=0, help="item index in the header")
ap.add_argument("--enable", type=int, choices=[0, 1], default=1,
                help="send 0x57 [b] before the item (1 = PlannerMainFragment)")
ap.add_argument("--dry-run", action="store_true", help="print the frames, send nothing")
ap.add_argument("--wait", action="store_true", help="wait for the window to close")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


now = datetime.datetime.now()
start = now + datetime.timedelta(seconds=args.start_delay)
end = start + datetime.timedelta(seconds=args.duration)
image = make_image(args.pattern)
frames = build_item(args.count, args.index, start, end, args.voice, args.play_mode,
                    args.cycle_mask, [image])

say(f"pattern={args.pattern} window={start.strftime('%H:%M:%S')}..{end.strftime('%H:%M:%S')} "
    f"cycle={args.cycle_mask} play_mode={args.play_mode} voice={args.voice} "
    f"frames={len(frames)} payload={len(frames[0])}B")
for number, frame in enumerate(frames):
    say(f"  frame {number}: header={frame[:10].hex()} total={len(frame)}B")

if args.dry_run:
    for frame in frames:
        print("   wire:", encode_frame(CMD_SET_TIME_MANAGE_INFO, frame).hex())
    log.close()
    raise SystemExit(0)

client = SPPClient("MiniToo")
try:
    if args.enable is not None:
        say(f"sending 0x57 [{args.enable}] (planner enable/ctrl)")
        client.send_frame(CMD_GET_TIME_MANAGE_CTRL, bytes([args.enable]))
        for frame in client.drain_frames(1.5):
            say("   <- " + json.dumps({k: (v.hex() if isinstance(v, bytes) else v)
                                       for k, v in frame.items() if k != "raw"})[:200])

    for number, frame in enumerate(frames):
        wire = client.send_frame(CMD_SET_TIME_MANAGE_INFO, frame)
        say(f"sent 0x56 frame {number} ({len(wire)} bytes on the wire)")
        for response in client.drain_frames(1.5):
            say("   <- " + json.dumps({k: (v.hex() if isinstance(v, bytes) else v)
                                       for k, v in response.items() if k != "raw"})[:200])

    say(f"window opens at {start.strftime('%H:%M:%S')} - watch the device")
    if args.wait:
        remaining = (end - datetime.datetime.now()).total_seconds() + 10
        say(f"waiting {remaining:.0f}s for the window to close")
        time.sleep(max(remaining, 5.0))
        for response in client.drain_frames(2.0):
            say("   <- " + json.dumps({k: (v.hex() if isinstance(v, bytes) else v)
                                       for k, v in response.items() if k != "raw"})[:200])
finally:
    client.close()
    log.close()
