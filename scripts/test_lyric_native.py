#!/usr/bin/env python3
"""A1 native lyrics, step 2: drive the device's own lyric renderer through macOS AVRCP.

Findings so far (docs/device-verification.md, experiment 18):
  * The device is the AVRCP Controller; the phone is the Target.
  * The music app answers the device's element-attribute request with
    attribute 1 (Title) = current lyric line, attribute 2 (Artist) = song title.
  * macOS already holds the AVRCP link to the device (system service owns PSM
    0x0017), so our own L2CAP listener never sees it - but macOS answers with
    whatever "now playing" metadata the frontmost media app publishes.

So: route audio to the device, enter lyric mode, and play silent files whose
Title/Artist tags are our lyric line / song title. If the device renders them,
we have native lyric injection.

The audio files are digitally silent, and the system volume is set to minimum.
"""
from __future__ import annotations

import argparse
import datetime
import json
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import (  # noqa: E402
    CMD_EXT,
    CMD_HOT_PAUSE_FILE_SEND,
    EXT_GET_DEVICE_INFO,
    SPPClient,
)

ROOT = Path(__file__).resolve().parent.parent
AUDIO_TOOL = ROOT / "scripts" / "bin" / "set_audio_output"
LOG = ROOT / "artifacts" / "evidence" / "runtime" / "20261210-132940" / "lyric-native.log"
CLOCK_LIST = ROOT / "scripts" / "clock_list.json"

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--files", nargs="+", required=True, help="audio files to play in order")
ap.add_argument("--hold", type=float, default=15.0, help="seconds to watch each file")
ap.add_argument("--volume", default="0.02", help="output volume for the device (0..1)")
ap.add_argument("--clock-id", type=int, default=996)
ap.add_argument("--no-audio-switch", action="store_true")
ap.add_argument("--no-restore", action="store_true")
ap.add_argument("--restore-audio", default="MacBook Pro", help="output device to restore afterwards")
args = ap.parse_args()

log = LOG.open("a")


def say(msg: str) -> None:
    line = f"{datetime.datetime.now().strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()


def osa(script: str) -> str:
    proc = subprocess.run(["osascript", "-e", script], capture_output=True, text=True)
    if proc.returncode != 0:
        say(f"osascript failed: {proc.stderr.strip()[:200]}")
    return proc.stdout.strip()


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


if not args.no_audio_switch:
    if not AUDIO_TOOL.exists():
        say(f"missing {AUDIO_TOOL}; build with: swiftc scripts/set_audio_output.swift -o scripts/bin/set_audio_output")
        raise SystemExit(1)
    out = subprocess.run([str(AUDIO_TOOL), "--set", "MiniToo", "--volume", args.volume],
                         capture_output=True, text=True)
    say(f"audio output: {out.stdout.strip() or out.stderr.strip()}")
    subprocess.run(["osascript", "-e", "set volume output volume 1"], capture_output=True, text=True)
    say("system volume set to minimum (1/100)")
    time.sleep(3.0)

client = SPPClient("MiniToo")
try:
    client.send_json({"Command": "Lyric/Enter"})
    say("Lyric/Enter sent")
    client.drain_frames(1.0)

    for index, path in enumerate(args.files, 1):
        p = Path(path).resolve()
        say(f"TEST {index:02d} playing {p.name}  <<< watch the device now")
        osa(f'tell application "Music" to play POSIX file "{p}"')
        time.sleep(2.0)
        now = osa('tell application "Music" to get {name of current track, artist of current track}')
        say(f"   Music now playing: {now}")
        time.sleep(args.hold)

    say("stopping Music playback")
    osa('tell application "Music" to stop')

    if not args.no_restore:
        say("restoring the clock face")
        restore_clock(client)
        say("restore done")
finally:
    client.close()
    if not args.no_audio_switch and args.restore_audio:
        out = subprocess.run([str(AUDIO_TOOL), "--set", args.restore_audio],
                             capture_output=True, text=True)
        say(f"audio output restored: {out.stdout.strip() or out.stderr.strip()}")
    log.close()
