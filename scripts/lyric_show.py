#!/usr/bin/env python3
"""Show text/lyrics on MiniToo by rendering 160x128 frames and playing them via 0x8B.

MiniToo ignores every text channel we found (Danmaku/*, Voice/SendText, 0x86/0x87
LED word, Led/SetText), so text has to be drawn into pixels. Frames are rendered
by scripts/text_render.swift (CoreGraphics + CoreText, no dependencies) and sent
as a normal 0x8B animation, which is already hardware-verified.

Examples:
    python3 scripts/lyric_show.py --lines "第一句|第二句|第三句"
    python3 scripts/lyric_show.py --lrc song.lrc --speed 500
    python3 scripts/lyric_show.py --lines "HELLO" --size 28 --color FF0000 --no-restore
"""
from __future__ import annotations

import argparse
import datetime
import json
import math
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import (  # noqa: E402
    CMD_EXT,
    CMD_HOT_PAUSE_FILE_SEND,
    EXT_GET_DEVICE_INFO,
    SPPClient,
    build_0x8b_display_file,
)

ROOT = Path(__file__).resolve().parent.parent
RENDER_SRC = ROOT / "scripts" / "text_render.swift"
RENDER_BIN = ROOT / "scripts" / "bin" / "text_render"
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "lyric-show.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

MAX_FRAMES = 255
LRC_TAG = re.compile(r"\[(\d+):(\d+)(?:[.:](\d+))?\]")

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--lines", help="pipe separated text lines")
ap.add_argument("--lrc", type=Path, help="LRC file with [mm:ss.xx] timestamps")
ap.add_argument("--size", type=int, default=20, help="font size in px")
ap.add_argument("--color", default="FFFFFF")
ap.add_argument("--bg", default="000000")
ap.add_argument("--font", default="PingFang SC")
ap.add_argument("--speed", type=int, default=500, help="frame interval in ms")
ap.add_argument("--hold", type=int, default=2, help="frames per line when no timing is known")
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--no-restore", action="store_true")
ap.add_argument("--dry-run", action="store_true", help="render only, do not talk to the device")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def ensure_renderer() -> None:
    if RENDER_BIN.exists():
        return
    say(f"building renderer: swiftc {RENDER_SRC} -o {RENDER_BIN}")
    RENDER_BIN.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["swiftc", str(RENDER_SRC), "-o", str(RENDER_BIN)], check=True)


def parse_lrc(path: Path) -> list[tuple[str, int]]:
    entries: list[tuple[float, str]] = []
    for raw in path.read_text(encoding="utf-8", errors="ignore").splitlines():
        tags = LRC_TAG.findall(raw)
        text = LRC_TAG.sub("", raw).strip()
        if not tags or not text:
            continue
        for mm, ss, frac in tags:
            frac_ms = int((frac or "0").ljust(3, "0")[:3])
            entries.append((int(mm) * 60 + int(ss) + frac_ms / 1000.0, text))
    entries.sort()
    out: list[tuple[str, int]] = []
    for i, (start, text) in enumerate(entries):
        end = entries[i + 1][0] if i + 1 < len(entries) else start + 3.0
        out.append((text, max(200, int((end - start) * 1000))))
    return out


def collect_lines() -> list[tuple[str, int]]:
    if args.lrc:
        return parse_lrc(args.lrc)
    if args.lines:
        return [(text, args.hold * args.speed) for text in args.lines.split("|") if text.strip()]
    raise SystemExit("provide --lines or --lrc")


def render_frames(texts: list[str]) -> list[bytes]:
    ensure_renderer()
    with tempfile.NamedTemporaryFile("w", suffix=".txt", encoding="utf-8", delete=False) as fh:
        for text in texts:
            fh.write(text.replace("\n", " ") + "\n")
        list_path = fh.name
    out_path = list_path + ".raw"
    subprocess.run(
        [
            str(RENDER_BIN),
            "--out", out_path,
            "--size", str(args.size),
            "--color", args.color,
            "--bg", args.bg,
            "--font", args.font,
        ],
        stdin=open(list_path, "rb"),
        check=True,
    )
    data = Path(out_path).read_bytes()
    Path(list_path).unlink(missing_ok=True)
    Path(out_path).unlink(missing_ok=True)
    frame_len = 160 * 128 * 3
    if len(data) != frame_len * len(texts):
        raise RuntimeError(f"renderer returned {len(data)} bytes for {len(texts)} line(s)")
    return [data[i * frame_len : (i + 1) * frame_len] for i in range(len(texts))]


def restore_clock(client: SPPClient) -> None:
    client.send_frame(CMD_HOT_PAUSE_FILE_SEND, b"")
    time.sleep(0.3)
    client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
    frames = client.drain_frames(3.0)
    if any((f.get("json") or {}).get("Command") == "Channel/DeviceGetMyClock" for f in frames):
        client.send_json({"Command": "Channel/DeviceGetMyClock",
                          "ClockList": json.loads(CLOCK_LIST.read_text())})
        client.drain_frames(1.0)
    client.send_json({"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id})
    client.drain_frames(1.5)


lines = collect_lines()
say(f"{len(lines)} line(s), font={args.font} size={args.size} color=#{args.color} bg=#{args.bg}")

unique: list[str] = []
for text, _ in lines:
    if text not in unique:
        unique.append(text)
rendered = dict(zip(unique, render_frames(unique)))

total_ms = sum(dur for _, dur in lines)
speed = max(args.speed, math.ceil(total_ms / MAX_FRAMES))
frames: list[bytes] = []
for text, dur in lines:
    reps = max(1, round(dur / speed))
    frames.extend([rendered[text]] * reps)
if len(frames) > MAX_FRAMES:
    frames = frames[:MAX_FRAMES]

display_file = build_0x8b_display_file(frames, speed_ms=speed)
say(
    f"frames={len(frames)} speed={speed}ms total={total_ms}ms "
    f"file={len(display_file)} bytes header={display_file[:10].hex()}"
)

if args.dry_run:
    say("dry run: not sending")
    log.close()
    raise SystemExit(0)

client = SPPClient("MiniToo")
try:
    client.send_0x8b_display(display_file)
    say("lyric frames sent  <<< watch now")
    time.sleep(max(3.0, total_ms / 1000.0))
    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    log.close()
