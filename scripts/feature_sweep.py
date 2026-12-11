#!/usr/bin/env python3
"""Drive the official App feature by feature and record the exact SPP traffic.

The App is the only complete client, so its UI is the authoritative feature list.
This tool walks that list, tapping each entry while sampling the phone's HCI log,
and writes one report per feature: the full TX/RX frames it produced.

Requires `setprop persist.bluetooth.btsnoopdefaultmode full` with a working
btsnoop log (see AGENTS.md for the recipe). Falls back to logcat-only evidence
(cmd + payload length, no TX bytes) when HCI is unavailable.

    python3 scripts/feature_sweep.py --list            # show the sweep plan
    python3 scripts/feature_sweep.py --only 相簿        # sweep one feature
    python3 scripts/feature_sweep.py                   # sweep everything
    python3 scripts/feature_sweep.py --report          # summarise the last run

Reports land in `artifacts/sweep/<timestamp>/`.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))

import btsnoop_spp  # noqa: E402

HCI_DEVICE_PATH = "/data/misc/bluetooth/logs/btsnoop_hci.log"
OUT_ROOT = ROOT / "artifacts" / "sweep"


@dataclass
class Feature:
    """One entry in the App's ``更多`` page or the home grid."""

    name: str
    group: str
    note: str = ""
    # Screen position: which page it lives on, and the tap point.
    page: str = "more"
    point: tuple[int, int] = (0, 0)
    scroll: int = 0  # extra swipes needed after opening the page


# Positions captured from the live UI at 1200x2670. The layout is stable for
# this App version (3.8.50) on this device.
FEATURES: list[Feature] = [
    # ---- home grid (设备 page, no navigation needed) -----------------------
    Feature("像素涂鸦", "画画类", "PixelBean custom face", page="home", point=(173, 1957)),
    Feature("AI绘画", "画画类", "server-side generation", page="home", point=(458, 1957)),
    Feature("番茄时钟", "时间类", "Tomato/Start, cannot exit via protocol", page="home", point=(743, 1957)),
    Feature("相簿", "画画类", "0x8F album upload", page="home", point=(1028, 1957)),
    Feature("歌词显示", "技能类", "AVRCP title renderer", page="home", point=(173, 2198)),
    Feature("早安唤醒", "时间类", "Alarm/Set", page="home", point=(458, 2198)),
    Feature("音乐", "音乐类", "A2DP only", page="home", point=(743, 2198)),
    Feature("白噪声", "时间类", "WhiteNoise/*", page="home", point=(1028, 2198)),
    Feature("定时开关", "时间类", "0x1F power schedule", page="home", point=(173, 2428)),
    Feature("趣味游戏", "技能类", "0x17/0x21", page="home", point=(458, 2428)),
    Feature("像素填色", "画画类", "fill game", page="home", point=(743, 2428)),
    # ---- 更多 page: entries the home grid does not expose ----------------
    # (第一屏的 11 项与首页宫格重复，已省略；这些是「更多」独有的。)
    Feature("炫音工厂", "音乐类", "Mixer", page="more", point=(173, 1991), scroll=1),
    Feature("温馨留言", "音乐类", "0x7E/0x7F leave message", page="more", point=(458, 1991), scroll=1),
    Feature("秒表", "技能类", "0x72 [0,on]", page="more", point=(743, 2045), scroll=1),
    Feature("智能提醒", "技能类", "HomeNotification", page="more", point=(1039, 2045), scroll=1),
    Feature("倒计时", "技能类", "0x72 [3,on,m,s]", page="more", point=(173, 2256), scroll=1),
    Feature("噪音检测", "技能类", "HAZARDOUS: continuous beep", page="more", point=(458, 2256), scroll=1),
    Feature("记分板", "技能类", "HAZARDOUS: continuous beep", page="more", point=(743, 2256), scroll=1),
    Feature("天气预报", "技能类", "0x5D", page="more", point=(173, 2466), scroll=1),
    Feature("私密聊聊", "技能类", "HomeChat", page="more", point=(458, 2466), scroll=1),
    # ---- 更多 page, after two scrolls: 时间类 tail -------------------------
    Feature("时间安排", "时间类", "TimePlan/*", page="more", point=(173, 1644), scroll=2),
    Feature("纪念日", "时间类", "HomeCelebrations", page="more", point=(458, 1644), scroll=2),
]

# Never open these automatically: they make the device beep continuously and the
# sweep would be a nuisance. Listed so the gap is explicit rather than forgotten.
HAZARDOUS = {"噪音检测", "记分板"}


def adb(*args: str, binary: bool = False) -> bytes | str:
    out = subprocess.run(["adb", *args], capture_output=True, timeout=180).stdout
    return out if binary else out.decode(errors="replace")


def tap(point: tuple[int, int]) -> None:
    adb("shell", "input", "tap", str(point[0]), str(point[1]))


def swipe_up(times: int = 1) -> None:
    for _ in range(times):
        # A short swipe inside the scrolling area; distance chosen to move one row.
        adb("shell", "input", "swipe", "600", "2200", "600", "1500", "250")
        time.sleep(0.6)


def back() -> None:
    adb("shell", "input", "keyevent", "KEYCODE_BACK")
    time.sleep(1.0)


def hci_size() -> int:
    out = adb("shell", f"stat -c %s {HCI_DEVICE_PATH} 2>/dev/null").strip()
    try:
        return int(out)
    except ValueError:
        return -1


def pull_hci(dest: Path) -> bool:
    adb("shell", f"cp {HCI_DEVICE_PATH} /sdcard/snoop.log 2>/dev/null")
    adb("pull", "/sdcard/snoop.log", str(dest))
    return dest.exists() and dest.stat().st_size > 0


def parse_frames(path: Path) -> list[str]:
    """Return the human-readable frame lines `btsnoop_spp` prints."""
    result = subprocess.run(
        [sys.executable, str(ROOT / "scripts" / "btsnoop_spp.py"), str(path)],
        capture_output=True,
        text=True,
        timeout=300,
    )
    return result.stdout.splitlines()


def decode_frame(line: str) -> str:
    """Render one btsnoop_spp line, decoding JSON payloads for readability."""
    match = re.search(r"cmd=0x01 payload=([0-9a-f]+)", line)
    if match:
        try:
            body = bytes.fromhex(match.group(1)).decode("utf-8")
            parsed = json.loads(body)
            # Drop the large identifiers that only add noise.
            for key in ("Token", "UserId", "DeviceId", "DevicePassword"):
                parsed.pop(key, None)
            short = json.dumps(parsed, ensure_ascii=False, separators=(",", ":"))
            return line.split(" APP->DEV")[0] + " APP->DEV JSON " + short
        except (ValueError, UnicodeDecodeError):
            pass
    return line


def frame_key(line: str) -> str:
    """A semantic name for a frame.

    Filtering by command byte alone is useless for JSON traffic: every JSON
    command is 0x01, so `Photo/Enter` would be discarded as "seen in the
    background" merely because the handshake also sent some 0x01 frame.
    """
    match = re.search(r"APP->DEV JSON (\{.*\})", line)
    if match:
        try:
            return "json:" + str(json.loads(match.group(1)).get("Command", "?"))
        except json.JSONDecodeError:
            return "json:?"
    match = re.search(r"cmd=0x([0-9a-f]{2})(?: payload=(\S*))?", line)
    if match:
        cmd, payload = match.group(1), match.group(2) or ""
        # Keep a short payload prefix so 0xbd 2f differs from 0xbd 2b.
        return f"0x{cmd}" + (f":{payload}" if payload else "")
    return line[:40]


def keys_in(frames: list[str]) -> list[str]:
    return sorted({frame_key(decode_frame(f)) for f in frames})


def dedupe_frames(new_lines: list[str], already: set[str]) -> list[str]:
    """Keep only frame lines not seen before (timestamp is part of the line)."""
    fresh = []
    for line in new_lines:
        if line in already or not line.strip():
            continue
        already.add(line)
        fresh.append(line)
    return fresh


def ensure_screen_awake() -> None:
    adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
    state = adb("shell", "dumpsys power | grep -m1 'mWakefulness='").strip()
    if "Asleep" in state:
        adb("shell", "input", "keyevent", "KEYCODE_MENU")


def restart_app() -> None:
    adb("shell", "am force-stop com.divoom.Divoom")
    time.sleep(1.5)
    adb("shell", "monkey -p com.divoom.Divoom -c android.intent.category.LAUNCHER 1")
    time.sleep(12)


def reset_to_home() -> None:
    """Pop back to the home screen without restarting the App.

    Restarting would replay the whole connection handshake (~50 frames), which
    then gets attributed to whatever feature is measured next. Three backs
    reliably clears any feature page stack back to HomeActivity.
    """
    for _ in range(3):
        adb("shell", "input", "keyevent", "KEYCODE_BACK")
        time.sleep(0.5)
    time.sleep(0.8)


def goto(device: Feature, home_point: tuple[int, int] = (120, 2525), more_point: tuple[int, int] = (1028, 2428)) -> None:
    """Navigate from a known state to the page a feature lives on."""
    reset_to_home()
    tap(home_point)  # bottom nav: 设备
    time.sleep(1.2)
    if device.page == "home":
        return
    tap(more_point)  # 更多 tile in the home grid
    time.sleep(2.0)
    if device.scroll:
        swipe_up(device.scroll)


IDLE_SECONDS = 50


def capture_periodic(outdir: Path, seen: set[str]) -> set[str]:
    """Collect the commands the App emits on its own, with no UI interaction.

    The App re-sends Device/SetUTC, Tomato/*, TimePlan/* and
    Channel/DeviceGetMyClock roughly every 20-40 s, so anything sampled during
    a short control window underestimates the background set. Idle for longer
    than one full cycle and treat everything seen as periodic.
    """
    print(f"sampling {IDLE_SECONDS}s of idle traffic ...", file=sys.stderr)
    if not pull_hci(outdir / "idle.log"):
        return set()
    fresh = dedupe_frames(parse_frames(outdir / "idle.log"), seen)
    keys = set(keys_in(fresh))
    print(f"periodic baseline: {len(keys)} distinct commands", file=sys.stderr)
    return keys


def sweep(features: list[Feature], outdir: Path, keep_hci: bool) -> list[dict]:
    outdir.mkdir(parents=True, exist_ok=True)
    results: list[dict] = []
    seen: set[str] = set()
    baseline_hci = outdir / "baseline.log"

    if pull_hci(baseline_hci):
        seen.update(parse_frames(baseline_hci))
        print(f"baseline: {len(seen)} frames already captured", file=sys.stderr)
    else:
        print("WARNING: no HCI log; falling back to logcat-only evidence", file=sys.stderr)

    # Sit on the 更多 page doing nothing, so the handshake and any periodic sync
    # are attributed to the App rather than to whichever feature is being tapped.
    restart_app()
    reset_to_home()
    tap((120, 2525))
    time.sleep(1.5)
    tap((1028, 2428))
    time.sleep(2.5)
    periodic = capture_periodic(outdir, seen)

    for index, feature in enumerate(features, 1):
        label = f"[{index}/{len(features)}] {feature.name}"
        if feature.name in HAZARDOUS:
            print(f"{label}: SKIPPED (would beep continuously)", file=sys.stderr)
            results.append({"feature": feature.name, "group": feature.group, "skipped": "hazardous audio"})
            continue

        print(f"{label} ({feature.group})", file=sys.stderr)
        adb("logcat", "-c")
        goto(feature)
        time.sleep(2.5)  # let the page settle; the handshake is already known

        size_before = hci_size()
        tap(feature.point)
        time.sleep(3.5)

        logcat = adb("shell", "logcat -d -t 8000")
        frag_lines = [ln for ln in logcat.splitlines() if "FragmentUtils" in ln]
        fragments = re.findall(r"add(?:Root)?Fragment (\w+)", " ".join(frag_lines))
        if fragments:
            fragment = fragments[-1]
        else:
            # No fragment change inside the window: report where we already are.
            on_resume = re.findall(r"(\w+) onResume", logcat)
            fragment = f"={on_resume[-1]}" if on_resume else ""

        capture = outdir / f"{index:02d}-{feature.name}.log"
        hci_grew = hci_size() > size_before if size_before >= 0 else False
        frames: list[str] = []
        if hci_grew and pull_hci(capture):
            frames = dedupe_frames(parse_frames(capture), seen)
            if not keep_hci:
                capture.unlink(missing_ok=True)

        spp_lines = [
            ln for ln in logcat.splitlines()
            if "SPPService" in ln or "SppDecodeHolder" in ln
        ]
        triggered = [k for k in keys_in(frames) if k not in periodic]

        entry = {
            "feature": feature.name,
            "group": feature.group,
            "fragment": fragment,
            "hci": hci_grew,
            "frames": [decode_frame(f) for f in frames],
            "background": sorted(periodic),
            "triggered": triggered,
            "spp_log": spp_lines,
        }
        results.append(entry)
        (outdir / "results.json").write_text(json.dumps(results, ensure_ascii=False, indent=1))

        print(f"    fragment={fragment or '?'} frames={len(frames)} "
              f"triggered={','.join(triggered) or 'none'}", file=sys.stderr)

        back()
        time.sleep(0.8)

    return results


def summarise(outdir: Path) -> None:
    path = outdir / "results.json"
    if not path.exists():
        raise SystemExit(f"no results in {outdir}")
    results = json.loads(path.read_text())
    print(f"{'feature':12} {'fragment':32} {'triggered':10} {'total':>5}  background")
    print("-" * 110)
    for entry in results:
        if entry.get("skipped"):
            print(f"{entry['feature']:12} {'—':32} {'—':10} {'—':>5}  {entry['skipped']}")
            continue
        print(f"{entry['feature']:12} {entry['fragment'] or '?':32} "
              f"{','.join(entry['triggered']) or '—':10} {len(entry['frames']):>5}  "
              f"{','.join(entry['background']) or '—'}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--list", action="store_true", help="print the sweep plan")
    parser.add_argument("--only", help="sweep only features whose name contains this")
    parser.add_argument("--report", nargs="?", const="latest", help="summarise a run directory")
    parser.add_argument("--keep-hci", action="store_true", help="keep per-feature btsnoop copies")
    parser.add_argument("--no-restart", action="store_true", help="do not restart the App first")
    args = parser.parse_args()

    if args.list:
        for feature in FEATURES:
            flag = " [HAZARD]" if feature.name in HAZARDOUS else ""
            print(f"{feature.name:14} {feature.group:6} page={feature.page:5} scroll={feature.scroll} "
                  f"point={feature.point} {feature.note}{flag}")
        return 0

    if args.report:
        target = args.report
        if target == "latest":
            dirs = sorted(p for p in OUT_ROOT.glob("*") if (p / "results.json").exists())
            if not dirs:
                raise SystemExit("no runs found")
            summarise(dirs[-1])
        else:
            summarise(Path(target))
        return 0

    selected = [f for f in FEATURES if not args.only or args.only in f.name]
    if not selected:
        raise SystemExit(f"no feature matches {args.only!r}")

    ensure_screen_awake()
    if not args.no_restart:
        restart_app()

    outdir = OUT_ROOT / time.strftime("%Y%m%d-%H%M%S")
    print(f"output: {outdir}", file=sys.stderr)
    results = sweep(selected, outdir, args.keep_hci)
    print(file=sys.stderr)
    summarise(outdir)
    return 0


if __name__ == "__main__":
    sys.exit(main())
