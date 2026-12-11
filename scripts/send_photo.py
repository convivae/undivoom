#!/usr/bin/env python3
"""Send a photo to a Divoom MiniToo through the `0x8F SPP_LOCAL_PICTURE` path.

This is the "specified image" path used by the App's 相簿 (album) feature. It is
different from `0x8B`:

- the payload is a **WebP (quality 80)** file, not raw RGB888 and not JPEG;
- a 12-byte **preamble frame** announces the file length before the chunks;
- chunks carry their own `01 | totalLen:u32LE | index:u16LE` header.

Reverse-engineered from `BluePhotoModel.o()` / `AbstractC0517e.d()` /
`p027c4/h.f()`. See docs/protocol-spec.md §3.

    preamble payload = 00 | len:u32LE | id:u32LE | subIndex:u8 | groups:u8 | groupIndex:u8
    chunk payload    = 01 | totalLen:u32LE | index:u16LE | up to 256 bytes

`subIndex` selects which of the two files the App sends per photo:
0 = WebP photo, 1 = Zstandard raw pixels at the device's pixel size.

Usage:
    python3 scripts/send_photo.py path/to/image.png
    python3 scripts/send_photo.py path/to/image.png --id 1 --quality 80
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

# The MiniToo panel is 128x128 (verified through 0x8B). The App's album UI says
# "160*128", which is the App's generic photo size for other panels.
PANEL = 128


def to_webp(src: Path, size: int, quality: int) -> bytes:
    """Letterbox `src` into a square WebP of `size`, quality `quality`.

    ffmpeg (letterbox/resize) -> PNG -> cwebp (encode). Splitting it this way
    avoids depending on an ffmpeg build with libwebp compiled in.
    """
    for tool in ("ffmpeg", "cwebp"):
        if shutil.which(tool) is None:
            raise SystemExit(f"{tool} not found (brew install ffmpeg webp)")
    with tempfile.TemporaryDirectory() as tmp:
        png = Path(tmp) / "frame.png"
        out = Path(tmp) / "frame.webp"
        vf = (
            f"scale={size}:{size}:force_original_aspect_ratio=decrease,"
            f"pad={size}:{size}:(ow-iw)/2:(oh-ih)/2:color=black"
        )
        subprocess.run(
            [
                "ffmpeg", "-y", "-loglevel", "error",
                "-i", str(src),
                "-vf", vf,
                "-frames:v", "1",
                str(png),
            ],
            check=True,
        )
        subprocess.run(
            ["cwebp", "-quiet", "-q", str(quality), str(png), "-o", str(out)],
            check=True,
        )
        return out.read_bytes()


def build_preamble(length: int, file_id: int, sub_index: int, groups: int, group_index: int) -> bytes:
    return struct.pack("<BIBBBB", 0x00, length, file_id, sub_index, groups, group_index)


def build_chunks(payload: bytes) -> list[bytes]:
    total = len(payload)
    frames = []
    for index in range(0, (total + CHUNK_SIZE - 1) // CHUNK_SIZE):
        start = index * CHUNK_SIZE
        frames.append(struct.pack("<BIB", 0x01, total, index) + payload[start : start + CHUNK_SIZE])
    return frames


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("path", type=Path)
    parser.add_argument("--target", default=DEFAULT_TARGET)
    parser.add_argument("--channel", type=int, default=1)
    parser.add_argument("--id", type=int, default=0, help="file id (BluePhotoModel.f18076d)")
    parser.add_argument("--sub-index", type=int, default=0, choices=[0, 1], help="0=WebP, 1=Zstd pixels")
    parser.add_argument("--quality", type=int, default=80)
    parser.add_argument("--size", type=int, default=PANEL)
    parser.add_argument("--pace", type=float, default=0.006, help="delay between chunks (App uses ~5.5ms)")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    payload = to_webp(args.path, args.size, args.quality)
    groups = 1
    preamble = build_preamble(len(payload), args.id, args.sub_index, groups, 0)
    chunks = build_chunks(payload)
    print(f"webp {len(payload)} bytes -> preamble {preamble.hex()} + {len(chunks)} chunks of {CHUNK_SIZE}")

    if args.dry_run:
        print("first chunk:", chunks[0][:16].hex(), "...")
        return 0

    client = minitoo.SPPClient(args.target, args.channel)
    try:
        print(client.ready_line)
        client.send_frame(CMD_LOCAL_PICTURE, preamble)
        time.sleep(0.15)
        for index, chunk in enumerate(chunks):
            client.send_frame(CMD_LOCAL_PICTURE, chunk)
            if index % 20 == 0:
                pass
            time.sleep(args.pace)
        print(f"sent {len(chunks)} chunks")
        acks = client.drain_frames(1.5)
        for frame in acks:
            if frame.get("acked_cmd") == CMD_LOCAL_PICTURE:
                print(f"  ack 8F status=0x{frame.get('status', 0):02x} data={(frame.get('data') or b'').hex() or '-'}")
    finally:
        client.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
