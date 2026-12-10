#!/usr/bin/env python3
"""Native lyric player: drive the device's own lyric renderer from a lyric timeline.

Verified mechanism (docs/device-verification.md, experiment 18.6):
the device is an AVRCP Controller and takes the *current lyric line* from the
audio source's Title attribute. So a track whose `title` tag is a lyric line
shows that line on the device - no Divoom App involvement, no frame rendering.

This script turns a lyric timeline into one digitally silent AAC file per line,
where each file's *duration* equals the line's on-screen time. Playing the
folder sequentially in a phone music app (QQ Music verified) therefore plays
the whole lyric with the right timing, because the app advances to the next
track - and the AVRCP Title - exactly when the line should change.

    python3 scripts/lyric_native.py --lrc song.lrc --song "海阔天空" --artist BEYOND
    python3 scripts/lyric_native.py --lines "第一句|第二句|第三句" --interval 3

The files are silent and the phone's media volume should stay low.
"""
from __future__ import annotations

import argparse
import datetime
import re
import subprocess
import sys
import time
from pathlib import Path

LRC_TIME = re.compile(r"\[(\d+):(\d+(?:\.\d+)?)\]")
LRC_TAG = re.compile(r"^\[(ti|ar|al|by|offset|length|re|ve):.*\]$", re.IGNORECASE)

ROOT = Path(__file__).resolve().parent.parent


def parse_lrc(text: str) -> list[tuple[float, str]]:
    entries: list[tuple[float, str]] = []
    for raw in text.splitlines():
        raw = raw.strip()
        if not raw or LRC_TAG.match(raw):
            continue
        stamps = LRC_TIME.findall(raw)
        if not stamps:
            continue
        line = LRC_TIME.sub("", raw).strip()
        if not line:
            continue
        for minute, second in stamps:
            entries.append((int(minute) * 60 + float(second), line))
    entries.sort(key=lambda item: item[0])
    return entries


def build_timeline(args: argparse.Namespace) -> list[tuple[float, str]]:
    if args.lrc:
        entries = parse_lrc(Path(args.lrc).read_text(encoding="utf-8"))
        if not entries:
            raise SystemExit(f"no timed lines found in {args.lrc}")
        return entries
    lines = [line.strip() for line in args.lines.split("|") if line.strip()]
    if not lines:
        raise SystemExit("--lines produced no text")
    return [(index * args.interval, line) for index, line in enumerate(lines)]


def durations(entries: list[tuple[float, str]], tail: float, minimum: float) -> list[float]:
    out: list[float] = []
    for index, (start, _) in enumerate(entries):
        if index + 1 < len(entries):
            span = entries[index + 1][0] - start
        else:
            span = tail
        out.append(max(span, minimum))
    return out


def make_file(path: Path, seconds: float, title: str, artist: str, album: str) -> None:
    subprocess.run(
        [
            "ffmpeg", "-v", "error", "-y",
            "-f", "lavfi", "-i", "anullsrc=r=44100:cl=stereo",
            "-t", f"{seconds:.3f}",
            "-metadata", f"title={title}",
            "-metadata", f"artist={artist}",
            "-metadata", f"album={album}",
            "-c:a", "aac",
            str(path),
        ],
        check=True,
    )


def adb(serial: str | None, *args: str) -> subprocess.CompletedProcess:
    cmd = ["adb"] + (["-s", serial] if serial else []) + list(args)
    return subprocess.run(cmd, capture_output=True, text=True)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    source = ap.add_mutually_exclusive_group(required=True)
    source.add_argument("--lrc", help="LRC file with [mm:ss.xx] timestamps")
    source.add_argument("--lines", help="lyric lines separated by |, evenly spaced")
    ap.add_argument("--interval", type=float, default=3.0, help="seconds per line with --lines")
    ap.add_argument("--song", default="", help="song title reported as the AVRCP Artist attribute")
    ap.add_argument("--artist", default="", help="artist name (appended to --song)")
    ap.add_argument("--album", default="undivoom-lyric")
    ap.add_argument("--tail", type=float, default=5.0, help="duration of the last line")
    ap.add_argument("--min-duration", type=float, default=0.5)
    ap.add_argument("--serial", help="adb device serial (default: the only attached device)")
    ap.add_argument("--local-dir", default=str(ROOT / "artifacts" / "test-media" / "lyric-run"))
    ap.add_argument("--remote-dir", default="/sdcard/Music/lyric-run")
    ap.add_argument("--no-push", action="store_true", help="only generate the local files")
    ap.add_argument("--dry-run", action="store_true", help="print the timeline without encoding")
    args = ap.parse_args()

    entries = build_timeline(args)
    spans = durations(entries, args.tail, args.min_duration)
    artist = " ".join(part for part in (args.song, args.artist) if part) or "undivoom"

    print(f"lines={len(entries)} total={sum(spans):.1f}s artist={artist!r}")
    for index, ((start, line), span) in enumerate(zip(entries, spans), 1):
        print(f"  {index:03d} t={start:7.2f}s dur={span:5.2f}s  {line}")

    if args.dry_run:
        return

    local = Path(args.local_dir)
    if local.exists():
        for old in local.glob("*.m4a"):
            old.unlink()
    local.mkdir(parents=True, exist_ok=True)

    for index, ((_, line), span) in enumerate(zip(entries, spans), 1):
        make_file(local / f"{index:03d}.m4a", span, line, artist, args.album)
    print(f"generated {len(entries)} files in {local}")

    if args.no_push:
        return

    adb(args.serial, "shell", "mkdir", "-p", args.remote_dir)
    for old in adb(args.serial, "shell", "ls", args.remote_dir).stdout.split():
        if old.endswith(".m4a"):
            adb(args.serial, "shell", "rm", "-f", f"{args.remote_dir}/{old}")
    push = adb(args.serial, "push", str(local) + "/.", args.remote_dir)
    if push.returncode != 0:
        raise SystemExit(f"adb push failed: {push.stderr.strip()[:300]}")
    print(f"pushed to {args.remote_dir}")

    # Ask MediaProvider to index every file (it is not always automatic).
    for index in range(1, len(entries) + 1):
        adb(args.serial, "shell", "content", "call",
            "--uri", "content://media/external/audio/media",
            "--method", "scan_file",
            "--arg", f"{args.remote_dir}/{index:03d}.m4a")

    # MediaStore stores /sdcard as /storage/emulated/0 in _data.
    stored = args.remote_dir.replace("/sdcard", "/storage/emulated/0", 1)
    # Pass the whole remote command as ONE argument: adb shell otherwise joins
    # the argv with spaces and the remote shell loses the quoting of --where.
    query_cmd = (
        "content query --uri content://media/external/audio/media "
        "--projection _id:title:_data "
        f"--where \"_data like '{stored}%'\""
    )
    rows: list[str] = []
    for attempt in range(6):
        query = adb(args.serial, "shell", query_cmd)
        rows = [row for row in query.stdout.splitlines() if "_id=" in row]
        if len(rows) >= len(entries):
            break
        time.sleep(2.0)
    print(f"MediaStore rows: {len(rows)}")
    for row in sorted(rows, key=lambda text: text.split("_data=")[-1]):
        print("   " + row.strip()[:150])
    if len(rows) != len(entries):
        print("WARNING: MediaStore has not indexed every file yet; re-check with:")
        print(f"  adb shell {query_cmd}")

    stamp = datetime.datetime.now().strftime("%H:%M:%S")
    print(f"\n[{stamp}] Next step on the phone (device must be in lyric mode):")
    print(f"  1. open QQ Music -> local music -> folder {args.remote_dir}")
    print("  2. play all files in order (sequential playback, no shuffle)")
    print("  3. the device should show each line for its file duration")
    print("\nFiles are silent; keep the phone media volume low.")


if __name__ == "__main__":
    sys.exit(main())
