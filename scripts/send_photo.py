#!/usr/bin/env python3
"""Send a photo to a Divoom MiniToo via `0x8F SPP_LOCAL_PICTURE` (the 相簿 path).

Byte layout verified against a real HCI capture of the App's album send
(79 frames: 1 preamble + 78 chunks, contiguous indices, reassembled file
matched the declared length exactly). See docs/protocol-spec.md §3.

Transport:

    preamble = 0x8F [00] [fileLen:u32LE]
    chunk    = 0x8F [01] [fileLen:u32LE] [index:u16LE] [<=256 bytes]

File content (a display file wrapping a JPEG):

    [0]     0x1F    format code (JPEG still photo)
    [1]     0x01    frame count
    [2:4]   speed   u16BE ms, album slide interval (App uses 2000)
    [4]     rowCnt  128 / 16 = 8
    [5]     colCnt  160 / 16 = 10
    [6:10]  dataLen u32BE
    [10:]   JPEG bytes

The MiniToo panel is **160x128**, not 128x128 — `rowCnt`/`colCnt` are the panel
size divided by 16. That is why the App's album UI says "160*128".

Usage:
    python3 scripts/send_photo.py picture.png
    python3 scripts/send_photo.py picture.png --speed 3000 --dry-run
"""

from __future__ import annotations

import argparse
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import minitoo  # noqa: E402

CMD_LOCAL_PICTURE = 0x8F
CHUNK_SIZE = 256
DEFAULT_TARGET = "Divoom MiniToo-Audio-Conv"

PANEL_W, PANEL_H = 160, 128
FORMAT_JPEG_STILL = 0x1F


def encode_jpeg(src: Path, width: int, height: int, quality: int = 90) -> bytes:
    """Letterbox `src` into width x height and return JPEG bytes."""
    if shutil.which("ffmpeg") is None:
        raise SystemExit("ffmpeg not found (brew install ffmpeg)")
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "frame.jpg"
        vf = (
            f"scale={width}:{height}:force_original_aspect_ratio=decrease,"
            f"pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=black"
        )
        subprocess.run(
            [
                "ffmpeg", "-y", "-loglevel", "error",
                "-i", str(src),
                "-vf", vf,
                "-q:v", str(quality),
                "-frames:v", "1",
                str(out),
            ],
            check=True,
        )
        return out.read_bytes()


def build_display_file(jpeg: bytes, speed_ms: int = 2000, width: int = PANEL_W, height: int = PANEL_H) -> bytes:
    header = struct.pack(
        ">BBHBB", FORMAT_JPEG_STILL, 1, speed_ms, height // 16, width // 16
    ) + struct.pack(">I", len(jpeg))
    return header + jpeg


def build_frames(display_file: bytes) -> list[bytes]:
    total = len(display_file)
    frames = [struct.pack("<BI", 0x00, total)]
    for index in range(0, (total + CHUNK_SIZE - 1) // CHUNK_SIZE):
        start = index * CHUNK_SIZE
        frames.append(
            struct.pack("<BIH", 0x01, total, index) + display_file[start : start + CHUNK_SIZE]
        )
    return frames


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("path", type=Path)
    parser.add_argument("--target", default=DEFAULT_TARGET)
    parser.add_argument("--channel", type=int, default=1)
    parser.add_argument("--speed", type=int, default=2000, help="album slide interval in ms")
    parser.add_argument("--width", type=int, default=PANEL_W)
    parser.add_argument("--height", type=int, default=PANEL_H)
    parser.add_argument("--quality", type=int, default=90, help="ffmpeg -q:v, 2=best .. 31=worst")
    parser.add_argument("--pace", type=float, default=0.006, help="delay between chunks (App uses ~5.5ms)")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    jpeg = encode_jpeg(args.path, args.width, args.height, args.quality)
    display = build_display_file(jpeg, args.speed, args.width, args.height)
    frames = build_frames(display)
    print(
        f"jpeg {len(jpeg)} bytes, display file {len(display)} bytes, "
        f"{len(frames) - 1} chunks of {CHUNK_SIZE}, rowCnt={args.height // 16} colCnt={args.width // 16}"
    )
    if args.dry_run:
        print("preamble:", frames[0].hex())
        print("chunk 0 :", frames[1][:24].hex(), "...")
        return 0

    client = minitoo.SPPClient(args.target, args.channel)
    try:
        print(client.ready_line)
        for frame in frames:
            client.send_frame(CMD_LOCAL_PICTURE, frame)
            time.sleep(args.pace if len(frame) > 7 else 0.1)
        print(f"sent {len(frames)} frames")
        acks = [f for f in client.drain_frames(2.0) if f.get("acked_cmd") == CMD_LOCAL_PICTURE]
        bad = [f for f in acks if f.get("status") != 0x55]
        print(f"acks: {len(acks)} (non-0x55: {len(bad)})")
        for frame in acks[:3]:
            print(f"  ack data={(frame.get('data') or b'').hex() or '-'}")
    finally:
        client.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
