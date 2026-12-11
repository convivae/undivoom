#!/usr/bin/env python3
"""Build a per-feature SPP report from captured evidence, without the device.

`feature_sweep.py` drives the App, but UI automation drifts: a missed tap lands
on the wrong tile and the report silently lies. This script instead mines what was
already recorded — the logcat buffer (every SPP write the App made) and the HCI
log (the full bytes) — and correlates frames with `FragmentUtils: addFragment X`
lines, which are the App's own record of which page opened.

    python3 scripts/sweep_report.py --logcat artifacts/sweep/logcat-*.log \
                                    --hci artifacts/sweep/hci-*.log

Because the App re-sends its handshake every 20-40 s, commands in IDLE_COMMANDS
are attributed to the App rather than to whichever page was open.
"""

from __future__ import annotations

import argparse
import gzip
import json
import re
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))

# Fragment class → the App entry that opens it. Derived from the decompiled
# sources and confirmed by watching which tile produces which addFragment line.
FRAGMENT_FEATURES = {
    "DesignFragment": "像素涂鸦",
    "AiPixelFragment": "AI绘画",
    "TomatoMainFragment": "番茄时钟",
    "ImageGridFragment": "相簿",
    "LyricMainFragment": "歌词显示",
    "WifiAlarmMainFragment": "早安唤醒",
    "MusicMainFragment": "音乐",
    "WhiteNoiseMainFragment": "白噪声",
    "PowerMainFragment": "定时开关",
    "GameHorizontalMainFragment": "趣味游戏",
    "FillGameStartFragment": "像素填色",
    "StopwatchFragment": "秒表",
    "CountDownFragment": "倒计时",
    "WeatherFragment": "天气预报",
    "ChatEnterFragment": "私密聊聊",
    "WIfiPlannerMainFragment": "时间安排",
    "WifiMemorialFragment": "纪念日",
    "DiscoverAddFragment": "更多(入口页)",
    "MixerMainFragment": "炫音工厂",
    "WifiVoiceFragment": "温馨留言",
}

# The App's periodic handshake. Re-sent on a timer regardless of the open page,
# so it must never be attributed to a feature.
IDLE_COMMANDS = {
    "json:Device/SetUTC",
    "json:Channel/DeviceGetMyClock",
    "json:Tomato/ListCount",
    "json:Tomato/SendOneByOne",
    "json:TimePlan/ListCount",
    "json:TimePlan/SendOneByOne",
    "json:Device/GetStorageStatus",
    "json:None",
}

LOGCAT_TIME = re.compile(r"^(\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d{3})")


@dataclass
class Event:
    """Something the App did: opened a page or wrote a command."""

    time: float
    kind: str  # "fragment" | "write"
    name: str
    detail: str = ""


@dataclass
class FeatureReport:
    name: str
    opens: int = 0
    fragments: Counter = field(default_factory=Counter)
    writes: Counter = field(default_factory=Counter)
    # Commands seen only in HCI: some are never logged by the App at all (0x6A
    # is the known case), so the logcat view alone would miss them.
    hci_only: Counter = field(default_factory=Counter)
    hci: list[str] = field(default_factory=list)


def parse_logcat(path: Path) -> list[Event]:
    events: list[Event] = []
    # A single day boundary is enough; these captures never span midnight.
    day = 0
    # Evidence is archived gzipped to keep the worktree small.
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", errors="replace") as handle:
        for line in handle:
            match = LOGCAT_TIME.match(line)
            if not match:
                continue
            stamp = match.group(1)
            hour, minute, second = stamp[6:8], stamp[9:11], stamp[12:14]
            day = int(stamp[3:5])
            t = int(hour) * 3600 + int(minute) * 60 + float(second)

            frag = re.search(r"add(?:Root)?Fragment (\w+)", line)
            if frag:
                events.append(Event(t, "fragment", frag.group(1)))
                continue

            json_write = re.search(r"writeWifiJson (\{.*\})", line)
            if json_write:
                try:
                    command = json.loads(json_write.group(1)).get("Command", "?")
                except json.JSONDecodeError:
                    command = "?"
                events.append(Event(t, "write", f"json:{command}", json_write.group(1)[:200]))
                continue

            pixel_write = re.search(r"writePixel ([0-9a-fA-F]+) (\d+)", line)
            if pixel_write:
                cmd = pixel_write.group(1).lower()
                events.append(Event(t, "write", f"0x{cmd}", pixel_write.group(2)))
    return events


def parse_hci(path: Path) -> list[tuple[float, str, str]]:
    """Return (time_of_day, direction, decoded) for each captured frame."""
    target = path
    temporary: Path | None = None
    if path.suffix == ".gz":
        handle = tempfile.NamedTemporaryFile(suffix=".log", delete=False)
        with gzip.open(path, "rb") as source, handle:
            while chunk := source.read(1 << 20):
                handle.write(chunk)
        target = Path(handle.name)
        temporary = target
    try:
        result = subprocess.run(
            [sys.executable, str(ROOT / "scripts" / "btsnoop_spp.py"), str(target), "--tz", "0"],
            capture_output=True,
            text=True,
            timeout=600,
        )
    finally:
        if temporary:
            temporary.unlink(missing_ok=True)
    frames = []
    for line in result.stdout.splitlines():
        match = re.match(r"\d{4}-\d{2}-\d{2}T(\d{2}):(\d{2}):(\d{2})\.\d+\+\d{2}:\d{2} (\S+) (.*)", line)
        if not match:
            continue
        hour, minute, second, direction, rest = match.groups()
        # Parsed with --tz 0 so the wall clock matches logcat directly.
        t = int(hour) * 3600 + int(minute) * 60 + float(second)
        frames.append((t, direction, rest))
    return frames


def decode_hci_line(rest: str) -> str:
    match = re.match(r"APP->DEV cmd=0x01 payload=([0-9a-f]+)", rest)
    if match:
        try:
            parsed = json.loads(bytes.fromhex(match.group(1)).decode("utf-8"))
            for key in ("Token", "UserId", "DeviceId", "DevicePassword"):
                parsed.pop(key, None)
            return "JSON " + json.dumps(parsed, ensure_ascii=False, separators=(",", ":"))
        except (ValueError, UnicodeDecodeError):
            pass
    return rest


def build(logcats: list[Path], hcis: list[Path], window: float) -> dict[str, FeatureReport]:
    events: list[Event] = []
    for path in logcats:
        events.extend(parse_logcat(path))
    events.sort(key=lambda e: e.time)

    frames: list[tuple[float, str, str]] = []
    for path in hcis:
        frames.extend(parse_hci(path))
    frames.sort(key=lambda f: f[0])

    reports: dict[str, FeatureReport] = {}
    for index, event in enumerate(events):
        if event.kind != "fragment":
            continue
        feature = FRAGMENT_FEATURES.get(event.name)
        if not feature:
            continue
        report = reports.setdefault(feature, FeatureReport(feature))
        report.opens += 1
        report.fragments[event.name] += 1

        # Attribute the writes between this page open and the next page open,
        # capped at `window` seconds so a page that stays open doesn't absorb the
        # whole session.
        end = event.time + window
        for nxt in events[index + 1 :]:
            if nxt.kind == "fragment":
                end = min(end, nxt.time)
                break
        for follower in events[index + 1 :]:
            if follower.time > end:
                break
            if follower.kind == "write" and follower.name not in IDLE_COMMANDS:
                report.writes[follower.name] += 1

        # Full bytes for the same window, when HCI covers it.
        for t, direction, rest in frames:
            if not (event.time <= t <= end):
                continue
            report.hci.append(f"{t_to_clock(t)} {direction} {decode_hci_line(rest)}")
            if direction == "APP->DEV":
                cmd = re.search(r"cmd=0x([0-9a-f]{2})", rest)
                if cmd and f"0x{cmd.group(1)}" not in report.writes:
                    report.hci_only[f"0x{cmd.group(1)}"] += 1

    return reports


def t_to_clock(t: float) -> str:
    hour = int(t // 3600) % 24
    minute = int((t % 3600) // 60)
    second = int(t % 60)
    return f"{hour:02d}:{minute:02d}:{second:02d}"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--logcat", nargs="+", required=True, help="logcat capture file(s)")
    parser.add_argument("--hci", nargs="*", default=[], help="btsnoop capture file(s)")
    parser.add_argument("--window", type=float, default=10.0, help="seconds to attribute after a page opens")
    parser.add_argument("--json", type=Path, help="write the full report as JSON")
    args = parser.parse_args()

    logcats = [Path(p) for p in args.logcat]
    hcis = [Path(p) for p in args.hci if Path(p).exists() and Path(p).stat().st_size > 0]
    reports = build(logcats, hcis, args.window)

    print(f"{'feature':10} {'opens':>5} {'fragment':26} commands (App handshake excluded)")
    print("-" * 118)
    for name, report in sorted(reports.items(), key=lambda kv: -kv[1].opens):
        frag = report.fragments.most_common(1)[0][0]
        parts = [f"{c}×{n}" if n > 1 else c for c, n in report.writes.most_common()]
        parts += [f"{c}×{n}(HCI)" if n > 1 else f"{c}(HCI)" for c, n in report.hci_only.most_common()]
        print(f"{name:10} {report.opens:>5} {frag:26} {', '.join(parts) or '—'}")

    if args.json:
        payload = {
            name: {
                "opens": r.opens,
                "fragments": dict(r.fragments),
                "writes": dict(r.writes),
                "hci_only": dict(r.hci_only),
                "hci": r.hci,
            }
            for name, r in reports.items()
        }
        args.json.write_text(json.dumps(payload, ensure_ascii=False, indent=1))
        print(f"\nfull report: {args.json}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
