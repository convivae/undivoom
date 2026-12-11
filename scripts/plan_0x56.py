#!/usr/bin/env python3
"""B3 time plan over the Bluetooth path: 0x56 SPP_SET_TIME_MANAGE_INFO.

Reverse engineered from `BluePlannerModel.setTimeManageInfo()` -> `CmdManager.O2(Q2.p, PixelBean)`
-> `p027c4.h` (`l(header)` + `o(true)` + `s(...)` + `g(pixelBean)` + `d(bytes, cmd)`).

Header (10 bytes), one frame per plan item:

    [item count, item index, start hour, start minute, end hour, end minute,
     0, voice flag, play mode, cycle mask]

There is **no clock id**: a plan item shows an 11x11 pixel image during its time
window (a "time table" picture), which is why the JSON `TimePlan/*` path with
`PlanItemClockId` never triggered (experiment 23).

Pixel payload: `PixelBean.getListDataS()` splits `data` into frames of
`rowCnt * columnCnt * width * height * 3` bytes, i.e. **RGB888**; for the planner
images that is 363 bytes = 11 x 11 pixels x 3 channels (`width == 11`, `rowCnt == 11`,
`columnCnt == 1`, `height == 1`). `p027c4.h.a()` packs such a frame into 182 bytes by
taking the **high nibble** of every channel byte (so effectively RGB444) and
combining neighbouring nibbles:

    out[j] = (p[i] >> 4) | ((p[i+1] >> 4) << 4)      # i = 2j
    out[181] = p[362] >> 4                            # odd tail

Framing (`p027c4.h.e()`, used because `rowCnt == 11`): the payload is split into
182-byte chunks and every frame carries the header **plus all chunks sent so far**
(cumulative), so a single 363-byte image produces exactly one frame.

`0x57 SPP_GET_TIME_MANAGE_CTRL` is the planner switch (`CmdManager.W0(byte)`):
`0` = enable (`BluePlannerModel`), `1` = disable (`PlannerMainFragment` sends it
when the planner toggle is switched off).

    python3 scripts/plan_0x56.py --pattern cross --color 255,0,0 --start-delay 60 --wait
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
IMG_H = 11
IMG_BYTES = IMG_W * IMG_H * 3  # 363
PACKED_LEN = 182

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "plan-0x56.log"


def parse_color(text: str) -> tuple[int, int, int]:
    parts = [int(item) & 0xFF for item in text.split(",")]
    if len(parts) != 3:
        raise SystemExit(f"colour must be R,G,B - got {text!r}")
    return parts[0], parts[1], parts[2]


def make_image(pattern: str, color: tuple[int, int, int], color2: tuple[int, int, int]) -> bytes:
    """Return 363 bytes: 11x11 pixels, RGB888, row-major."""
    buf = bytearray(IMG_BYTES)
    for py in range(IMG_H):
        for px in range(IMG_W):
            if pattern == "solid":
                rgb = color
            elif pattern == "checker":
                rgb = color if (px + py) % 2 == 0 else color2
            elif pattern == "border":
                edge = px in (0, IMG_W - 1) or py in (0, IMG_H - 1)
                rgb = color if edge else color2
            elif pattern == "cross":
                rgb = color if (px == IMG_W // 2 or py == IMG_H // 2) else color2
            elif pattern == "stripes":
                rgb = color if py % 2 == 0 else color2
            elif pattern == "gradient":
                rgb = (color[0] * px // (IMG_W - 1), color[1] * py // (IMG_H - 1), color[2])
            else:
                raise SystemExit(f"unknown pattern {pattern!r}")
            offset = (py * IMG_W + px) * 3
            buf[offset:offset + 3] = bytes(rgb)
    return bytes(buf)


def pack_frame(frame: bytes) -> bytes:
    """`p027c4.h.a()`: 363 RGB bytes -> 182 packed bytes (high nibbles)."""
    if len(frame) < IMG_BYTES:
        raise ValueError(f"frame too short: {len(frame)} < {IMG_BYTES}")
    out = bytearray(PACKED_LEN)
    j = 0
    for i in range(0, IMG_BYTES, 2):
        if i == IMG_BYTES - 1:
            out[j] = (frame[i] & 0xFF) >> 4
        else:
            out[j] = (((frame[i] & 0xFF) >> 4) | (((frame[i + 1] & 0xFF) >> 4) << 4)) & 0xFF
        j += 1
    return bytes(out)


def build_frames(header: bytes, payload: bytes, chunk: int = PACKED_LEN,
                 framing: str = "f") -> list[bytes]:
    """`p027c4.h.d()` picks one of two framings.

    `e()` - only when `pixelBean.getRowCnt() == 11`: cumulative, every frame repeats
           the header plus *all* chunks sent so far.
    `f()` - everything else (the normal case: a single-panel 11x11 image has
           `rowCnt == 1`): `header + totalLen:u32LE + index:u16LE + chunk`.

    `CmdManager.O2` calls `l(header)`, `o(true)` and `s(true)`; `o(true)` only matters
    in the non-chunked branch of `f()`, and `i()`/`p()` are never called, so the
    widths are total length 4 bytes and index 2 bytes (little endian).
    """
    count = math.ceil(len(payload) / chunk)
    frames: list[bytes] = []
    if framing == "e":
        accumulated = b""
        offset = 0
        for index in range(count):
            size = chunk if index != count - 1 else len(payload) - chunk * index
            with_header = accumulated + header
            accumulated = with_header + payload[offset:offset + size]
            offset += size
            frames.append(accumulated)
        return frames

    if framing != "f":
        raise ValueError(f"unknown framing {framing!r}")
    offset = 0
    for index in range(count):
        size = chunk if index != count - 1 else len(payload) - chunk * index
        head = header + len(payload).to_bytes(4, "little") + index.to_bytes(2, "little")
        frames.append(head + payload[offset:offset + size])
        offset += size
    return frames


def build_item(count: int, index: int, start: datetime.datetime, end: datetime.datetime,
               voice: int, play_mode: int, cycle_mask: int, frames_rgb: list[bytes],
               framing: str = "f") -> list[bytes]:
    header = bytes([
        count & 0xFF, index & 0xFF,
        start.hour & 0xFF, start.minute & 0xFF,
        end.hour & 0xFF, end.minute & 0xFF,
        0,
        1 if voice else 0,
        play_mode & 0xFF,
        cycle_mask & 0xFF,
    ])
    payload = b"".join(pack_frame(frame) for frame in frames_rgb)
    return build_frames(header, payload, framing=framing)


ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("--pattern", default="cross",
                help="solid | checker | border | cross | stripes | gradient")
ap.add_argument("--color", default="255,0,0", help="primary colour R,G,B")
ap.add_argument("--color2", default="0,0,0", help="secondary colour R,G,B")
ap.add_argument("--start-delay", type=float, default=5.0, help="seconds until the window opens")
ap.add_argument("--duration", type=float, default=180.0, help="window length in seconds")
ap.add_argument("--cycle-mask", type=int, default=127, help="hex2To10 mask (127 = every day)")
ap.add_argument("--play-mode", type=int, default=0)
ap.add_argument("--voice", type=int, default=0)
ap.add_argument("--count", type=int, default=1, help="item count in the header")
ap.add_argument("--index", type=int, default=0, help="item index in the header")
ap.add_argument("--enable", type=int, choices=[0, 1], default=0,
                help="0x57 payload sent before the item (0 = enable, 1 = disable)")
ap.add_argument("--no-enable", action="store_true", help="do not send 0x57 at all")
ap.add_argument("--framing", choices=["f", "e"], default="f",
                help="f = header+totalLen+index+chunk (rowCnt != 11); "
                     "e = cumulative (rowCnt == 11)")
ap.add_argument("--dry-run", action="store_true", help="print the frames, send nothing")
ap.add_argument("--watch", type=float, default=30.0,
                help="seconds to listen for device pushes after sending")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def dump(frame: dict) -> str:
    return json.dumps({k: (v.hex() if isinstance(v, bytes) else v)
                       for k, v in frame.items() if k != "raw"})[:200]


now = datetime.datetime.now()
start = now + datetime.timedelta(seconds=args.start_delay)
end = start + datetime.timedelta(seconds=args.duration)
image = make_image(args.pattern, parse_color(args.color), parse_color(args.color2))
frames = build_item(args.count, args.index, start, end, args.voice, args.play_mode,
                    args.cycle_mask, [image], framing=args.framing)

say(f"pattern={args.pattern} color={args.color} color2={args.color2} framing={args.framing} "
    f"window={start.strftime('%H:%M:%S')}..{end.strftime('%H:%M:%S')} "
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
    if not args.no_enable:
        say(f"sending 0x57 [{args.enable}] ({'enable' if args.enable == 0 else 'disable'} planner)")
        client.send_frame(CMD_GET_TIME_MANAGE_CTRL, bytes([args.enable]))
        for response in client.drain_frames(1.5):
            say("   <- " + dump(response))

    for number, frame in enumerate(frames):
        wire = client.send_frame(CMD_SET_TIME_MANAGE_INFO, frame)
        say(f"sent 0x56 frame {number} ({len(wire)} bytes on the wire)")
        for response in client.drain_frames(1.5):
            say("   <- " + dump(response))

    say(f"window opens at {start.strftime('%H:%M:%S')} - glance at the device")
    deadline = time.time() + args.watch
    say(f"listening {args.watch:.0f}s for device pushes")
    while time.time() < deadline:
        for response in client.drain_frames(1.5):
            say("   <- " + dump(response))
finally:
    client.close()
    log.close()
