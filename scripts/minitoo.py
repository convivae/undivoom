#!/usr/bin/env python3
"""MiniToo RFCOMM/SPP protocol test harness for macOS."""

from __future__ import annotations

import argparse
import datetime
import json
import math
import os
import queue
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path
from typing import Callable

ROOT = Path(__file__).resolve().parent.parent
BRIDGE_SRC = ROOT / "scripts" / "spp_bridge.swift"
BRIDGE_BIN = ROOT / "scripts" / "bin" / "spp_bridge"

# Native panel geometry. Verified on hardware: 0x8B's rowCnt/colCnt are the panel
# size divided by 16, and the App's album JPEG is 160x128. The black border around
# the display is the bezel, not part of the panel.
PANEL_W = 160
PANEL_H = 128

CMD_JSON = 0x01
CMD_CHECK = 0x04
CMD_CHANGE_MODE = 0x05
CMD_SET_VOL = 0x08
CMD_GET_VOL = 0x09
CMD_SET_PLAY_STATUS = 0x0A
CMD_GET_PLAY_STATUS = 0x0B
CMD_LIGHT_CURRENT_LEVEL = 0x31
CMD_LIGHT_ADJUST_LEVEL = 0x32
CMD_SET_SYSTEM_TIME = 0x18
CMD_SET_BOX_MODE = 0x45
CMD_GET_BOX_MODE = 0x46
CMD_SET_SYSTEM_BRIGHT = 0x74
CMD_NEW_GIF_2020 = 0x8B
CMD_LOCAL_PICTURE = 0x8F
CMD_HOT_PAUSE_FILE_SEND = 0x9F
CMD_EXT = 0xBD

EXT_SET_GIF_TYPE = 0x13
EXT_SET_SCREEN_DIR = 0x23
EXT_SET_SCREEN_MIRROR = 0x24
EXT_GET_SYSTEM_TIME = 0x2E
EXT_GET_CLOCK_ID_INFO = 0x2A
EXT_GET_DEVICE_INFO = 0x2B
EXT_OPEN_SCREEN_CTRL = 0x2F
EXT_APP_SEND_GIF_START = 0x31
EXT_APP_SET_VOL = 0x34
EXT_APP_GET_VOL = 0x35
EXT_APP_SET_MUSIC_PLAY_PAUSE = 0x36

ZSTD_MAX_BYTES = 307200
ZSTD_WINDOW_LOG = 17
CHUNK_SIZE = 256


def encode_frame(cmd: int, payload: bytes = b"") -> bytes:
    """Encode a NewMode (u.k()) frame."""
    length = len(payload) + 3
    body = struct.pack("<HB", length, cmd & 0xFF) + payload
    checksum = sum(body) & 0xFFFF
    return b"\x01" + body + struct.pack("<H", checksum) + b"\x02"


class StreamFrameParser:
    """Incremental NewMode (0x01 ... 0x02) stream frame parser with checksum verification."""

    def __init__(self) -> None:
        self.buf = bytearray()

    def feed(self, data: bytes) -> list[dict]:
        self.buf.extend(data)
        frames: list[dict] = []
        while True:
            start = self.buf.find(b"\x01")
            if start < 0:
                self.buf.clear()
                break
            if start > 0:
                del self.buf[:start]
            if len(self.buf) < 7:
                break
            length = struct.unpack_from("<H", self.buf, 1)[0]
            total = length + 4
            if length < 3 or total > 65540:
                del self.buf[0]
                continue
            if len(self.buf) < total:
                break
            candidate = bytes(self.buf[:total])
            if candidate[-1] != 0x02:
                del self.buf[0]
                continue
            expected_sum = sum(candidate[1 : total - 3]) & 0xFFFF
            actual_sum = struct.unpack_from("<H", candidate, total - 3)[0]
            if expected_sum != actual_sum:
                del self.buf[0]
                continue
            del self.buf[:total]
            frames.append(parse_decoded_frame(candidate))
        return frames


def parse_decoded_frame(frame: bytes) -> dict:
    cmd = frame[3]
    payload = frame[4:-3]
    info: dict = {"cmd": cmd, "payload": payload, "raw": frame}
    if cmd == CMD_CHECK and len(payload) >= 2:
        info["acked_cmd"] = payload[0]
        info["status"] = payload[1]
        info["data"] = payload[2:]
        if payload[0] == CMD_JSON and len(payload) > 2:
            try:
                info["json"] = json.loads(payload[2:].decode("utf-8"))
            except Exception:
                pass
    return info


def parse_0x8b_ack(data: bytes) -> tuple[str, int | None]:
    """Classify a 0x04/0x8B acknowledgement payload.

    u.h(): data[0] == 0x00 -> device asks to send now; data[0] == 0x01 -> retransmit
    request, with the chunk index as u16LE at data[1:3] (I.K(bArr, 7, false)).
    """
    if not data:
        return ("unknown", None)
    if data[0] == 0x00:
        return ("start", None)
    if data[0] == 0x01 and len(data) >= 3:
        return ("retransmit", struct.unpack_from("<H", data, 1)[0])
    return ("unknown", None)


def build_set_system_time_payload(dt: datetime.datetime) -> bytes:
    """CmdManager.X0() payload: [year%100, year//100, month, day, hour, minute, second, weekday].

    weekday follows java.util.Calendar.DAY_OF_WEEK - 1, i.e. Sunday = 0 ... Saturday = 6.
    """
    return bytes(
        [
            dt.year % 100,
            dt.year // 100,
            dt.month,
            dt.day,
            dt.hour,
            dt.minute,
            dt.second,
            (dt.weekday() + 1) % 7,
        ]
    )


def zstd_compress_17(raw_rgb: bytes) -> bytes:
    """Compress raw RGB888 frames using standard Zstandard (level 20, windowLog<=17, with content size)."""
    zstd_bin = shutil.which("zstd")
    if not zstd_bin:
        raise RuntimeError("zstd binary not found in PATH")
    # Pass via temp file so zstd embeds Frame_Content_Size (required by embedded MCU decoders),
    # --long=17 caps window size to 128 KiB, and --no-check matches ZstdCompressCtx defaults.
    with tempfile.NamedTemporaryFile(delete=False) as tmp:
        tmp.write(raw_rgb)
        tmp_path = tmp.name
    try:
        proc = subprocess.run(
            [zstd_bin, "-20", "--ultra", "--long=17", "--no-check", "-c", tmp_path],
            capture_output=True,
            check=True,
        )
        return proc.stdout
    finally:
        os.unlink(tmp_path)


def build_0x8b_display_file(
    frames_rgb: list[bytes],
    speed_ms: int = 100,
    text: str = "",
    width: int = PANEL_W,
    height: int = PANEL_H,
) -> bytes:
    """Build the T3/c.f() 0x25 display file for RGB888 frames at width x height.

    Header: fmt(0x25) | frames | speed:u16BE | rowCnt | colCnt, then u32BE length.
    rowCnt/colCnt are the panel size divided by 16 (128/16=8, 160/16=10).
    """
    if not frames_rgb:
        raise ValueError("frames_rgb cannot be empty")
    if len(frames_rgb) > 255:
        raise ValueError(f"frame count {len(frames_rgb)} exceeds the u8 header field (max 255)")
    expected_frame_len = width * height * 3
    for idx, f in enumerate(frames_rgb):
        if len(f) != expected_frame_len:
            raise ValueError(f"Frame {idx} must be {expected_frame_len} bytes, got {len(f)}")
    speed_clamped = max(25, min(65535, int(speed_ms)))
    raw = b"".join(frames_rgb)
    compressed = zstd_compress_17(raw)
    if len(compressed) > ZSTD_MAX_BYTES:
        raise ValueError(f"Zstd output {len(compressed)} exceeds {ZSTD_MAX_BYTES} byte limit")
    header = struct.pack(
        ">BBHBB", 0x25, len(frames_rgb), speed_clamped, height // 16, width // 16
    )
    out = header + struct.pack(">I", len(compressed)) + compressed
    if text:
        tb = text.encode("utf-8")
        out += struct.pack(">I", len(tb)) + tb
    return out


def make_test_frame(pattern: str, variant: int = 0, width: int = PANEL_W, height: int = PANEL_H) -> bytes:
    """Generate a flat row-major RGB888 test frame at the panel size."""
    buf = bytearray(width * height * 3)
    lcg = (variant * 2654435761 + 12345) & 0x7FFFFFFF
    for y in range(height):
        for x in range(width):
            i = (y * width + x) * 3
            if pattern == "blank":
                r, g, b = 0, 0, 0
            elif pattern == "solid":
                colors = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)]
                r, g, b = colors[variant % len(colors)]
            elif pattern == "checker":
                on = ((x // 16) + (y // 16) + variant) % 2 == 0
                r, g, b = (255, 140, 0) if on else (10, 20, 40)
            elif pattern == "cross":
                if abs(x - width // 2) < 3 or abs(y - height // 2) < 3:
                    r, g, b = (255, 0, 60) if variant % 2 == 0 else (0, 220, 255)
                elif x < 4 or x >= width - 4 or y < 4 or y >= height - 4:
                    r, g, b = (255, 255, 255)
                else:
                    r, g, b = (0, 0, 0)
            elif pattern == "orient":
                # Asymmetric corner markers to verify orientation and RGB channel order.
                if x < 2 or x >= width - 2 or y < 2 or y >= height - 2:
                    r, g, b = (255, 255, 255)
                elif x < width // 4 and y < height // 4:
                    r, g, b = (255, 0, 0)  # top-left red
                elif x >= width - width // 4 and y < height // 4:
                    r, g, b = (0, 255, 0)  # top-right green
                elif x < width // 4 and y >= height - height // 4:
                    r, g, b = (0, 0, 255)  # bottom-left blue
                elif x >= width - width // 4 and y >= height - height // 4:
                    r, g, b = (255, 255, 0)  # bottom-right yellow
                else:
                    r, g, b = (0, 0, 0)
            elif pattern == "noise":
                # Deterministic pseudo-random pixels: compresses poorly, forcing many 0x8B chunks.
                lcg = (lcg * 1103515245 + 12345) & 0x7FFFFFFF
                r, g, b = lcg & 0xFF, (lcg >> 8) & 0xFF, (lcg >> 16) & 0xFF
            else:  # gradient
                r = (x * 2 + variant * 60) % 256
                g = (y * 2) % 256
                b = 180
            buf[i] = r
            buf[i + 1] = g
            buf[i + 2] = b
    return bytes(buf)


def load_frames_rgb(
    path: Path,
    max_frames: int = 1,
    stretch: bool = False,
    width: int = PANEL_W,
    height: int = PANEL_H,
) -> list[bytes]:
    """Decode an image or animation into width x height RGB888 frames (top-down rows)."""
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg binary not found in PATH")
    size = f"{width}:{height}"
    scale = (
        f"scale={size}"
        if stretch
        else f"scale={size}:force_original_aspect_ratio=decrease,"
        f"pad={size}:(ow-iw)/2:(oh-ih)/2:black"
    )
    proc = subprocess.run(
        [
            ffmpeg,
            "-v",
            "error",
            "-i",
            str(path),
            "-vf",
            scale,
            "-frames:v",
            str(max_frames),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ],
        capture_output=True,
        check=True,
    )
    frame_len = width * height * 3
    if not proc.stdout or len(proc.stdout) % frame_len:
        raise RuntimeError(f"Unexpected ffmpeg output size {len(proc.stdout)} bytes for {path}")
    return [proc.stdout[i : i + frame_len] for i in range(0, len(proc.stdout), frame_len)]


def probe_avg_frame_delay_ms(path: Path) -> int | None:
    """Best-effort average frame interval of an animation source (for --speed auto)."""
    ffprobe = shutil.which("ffprobe")
    if not ffprobe:
        return None
    proc = subprocess.run(
        [
            ffprobe,
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=nb_read_frames:format=duration",
            "-of",
            "json",
            str(path),
        ],
        capture_output=True,
        text=True,
    )
    try:
        info = json.loads(proc.stdout)
        frames = int(info["streams"][0]["nb_read_frames"])
        duration = float(info["format"]["duration"])
    except Exception:
        return None
    if frames < 2 or duration <= 0:
        return None
    return max(25, min(65535, round(duration * 1000 / frames)))


def ensure_bridge() -> Path:
    if (
        not BRIDGE_BIN.is_file()
        or not os.access(BRIDGE_BIN, os.X_OK)
        or BRIDGE_SRC.stat().st_mtime_ns > BRIDGE_BIN.stat().st_mtime_ns
    ):
        BRIDGE_BIN.parent.mkdir(parents=True, exist_ok=True)
        print(f"Compiling {BRIDGE_SRC.name}...", file=sys.stderr)
        subprocess.run(
            [
                "swiftc",
                "-swift-version",
                "5",
                "-framework",
                "IOBluetooth",
                "-framework",
                "Foundation",
                str(BRIDGE_SRC),
                "-o",
                str(BRIDGE_BIN),
            ],
            check=True,
        )
    if not BRIDGE_BIN.is_file() or not os.access(BRIDGE_BIN, os.X_OK):
        raise SystemExit(f"Expected an executable RFCOMM bridge at {BRIDGE_BIN}")
    return BRIDGE_BIN


# Sys/DevUpdateConf (device -> app push) -> Sys/SetConf (app -> device) field names.
SYS_PUSH_TO_SET = {
    "Time24Flag": "Time24Flag",
    "TemperatureMode": "TemperatureMode",
    "DateFormat": "DateFormat",
    "NotificationSound": "NotificationSound",
    "OnOffVolume": "OnOffVolume",
    "BluetoothAutoConnect": "BluetoothAutoConnect",
    "AutoPowerOff": "AutoPowerOff",
    "LTime": "LockScreenTime",
    "SProt": "ScreenProtection",
    "Language": "Language",
}


def read_sys_config(client: "SPPClient") -> dict:
    """Trigger a device-info sync and return the pushed Sys/DevUpdateConf payload."""
    for _ in range(2):
        client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
        for frame in client.drain_frames(4.0):
            payload = frame.get("json")
            if isinstance(payload, dict) and payload.get("Command") == "Sys/DevUpdateConf":
                return payload
    return {}


class SPPClient:
    """Subprocess client wrapping spp_bridge for synchronous & asynchronous MiniToo tests."""

    def __init__(self, target: str, channel: int | None = None) -> None:
        bridge = ensure_bridge()
        cmd = [str(bridge), "--connect", target]
        if channel is not None:
            cmd += ["--channel", str(channel)]
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self.parser = StreamFrameParser()
        self.frames: queue.Queue[dict] = queue.Queue()
        self.closed = threading.Event()
        self.ready_line: str | None = None
        self.ready_ev = threading.Event()

        threading.Thread(target=self._read_stdout, daemon=True).start()
        threading.Thread(target=self._read_stderr, daemon=True).start()

        if not self.ready_ev.wait(timeout=15):
            self.close()
            raise RuntimeError("Timed out waiting for RFCOMM READY")
        if self.ready_line is None:
            self.close()
            raise RuntimeError("Bridge exited before READY")

    def _read_stderr(self) -> None:
        assert self.proc.stderr is not None
        for line in self.proc.stderr:
            print(f"[bridge] {line.rstrip()}", file=sys.stderr)

    def _read_stdout(self) -> None:
        assert self.proc.stdout is not None
        for raw in self.proc.stdout:
            line = raw.strip()
            if line.startswith("READY "):
                self.ready_line = line
                self.ready_ev.set()
            elif line.startswith("RX "):
                data = bytes.fromhex(line[3:])
                for frame in self.parser.feed(data):
                    self.frames.put(frame)
            elif line == "CLOSED":
                self.closed.set()
                self.ready_ev.set()
                break
        self.closed.set()
        self.ready_ev.set()

    def send_frame(self, cmd: int, payload: bytes = b"") -> bytes:
        wire = encode_frame(cmd, payload)
        assert self.proc.stdin is not None
        self.proc.stdin.write(f"TX {wire.hex()}\n")
        self.proc.stdin.flush()
        return wire

    def send_json(self, obj: dict) -> bytes:
        raw = json.dumps(obj, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
        return self.send_frame(CMD_JSON, raw)

    def wait_frame(
        self,
        predicate: Callable[[dict], bool] | None = None,
        timeout: float = 3.0,
    ) -> dict | None:
        deadline = time.monotonic() + timeout
        buffered: list[dict] = []
        try:
            while True:
                rem = deadline - time.monotonic()
                if rem <= 0:
                    return None
                try:
                    f = self.frames.get(timeout=rem)
                except queue.Empty:
                    return None
                if predicate is None or predicate(f):
                    return f
                buffered.append(f)
        finally:
            for f in buffered:
                self.frames.put(f)

    def drain_frames(self, wait_s: float = 0.4) -> list[dict]:
        time.sleep(wait_s)
        out = []
        while True:
            try:
                out.append(self.frames.get_nowait())
            except queue.Empty:
                break
        return out

    def send_0x8b_display(
        self,
        display_file: bytes,
        pacing_ms: float = 10.0,
        settle_s: float = 2.0,
        fault: dict | None = None,
    ) -> dict:
        """Run 0xBD 0x31 -> 0x8B start -> chunked data, honouring device pacing hints and
        retransmission requests. Returns transfer statistics."""
        state: dict = {
            "total_len": len(display_file),
            "chunks": 0,
            "sent_chunks": 0,
            "retransmit_requests": [],
            "device_pacing_ms": None,
            "pacing_ms": pacing_ms,
            "rx_frames": [],
            "fault": None,
        }
        print("1) Sending 0xBD 0x31 pre-start (8 bytes)...")
        self.send_frame(CMD_EXT, bytes([EXT_APP_SEND_GIF_START]))
        time.sleep(0.05)

        total_len = len(display_file)
        print(f"2) Sending 0x8B start (total_len={total_len})...")
        self.send_frame(CMD_NEW_GIF_2020, struct.pack("<BI", 0x00, total_len))

        ack = self.wait_frame(
            lambda f: f.get("cmd") == CMD_CHECK and f.get("acked_cmd") == CMD_NEW_GIF_2020,
            timeout=5.0,
        )
        if not ack:
            raise RuntimeError("Timed out waiting for 0x8B start ACK (04 8B 55 ...)")
        state["rx_frames"].append(ack["raw"].hex())
        kind, _ = parse_0x8b_ack(ack.get("data", b""))
        print(f"   <- ACK status=0x{ack['status']:02x} data={ack['data'].hex()} ({kind})")
        if ack["status"] != 0x55 or kind != "start":
            raise RuntimeError(f"Unexpected 0x8B start ACK: {ack['raw'].hex()}")

        chunks = [
            display_file[i * CHUNK_SIZE : (i + 1) * CHUNK_SIZE]
            for i in range(math.ceil(total_len / CHUNK_SIZE))
        ]
        state["chunks"] = len(chunks)
        pending = list(range(len(chunks)))
        print(f"3) Sending {len(chunks)} chunk(s) at {state['pacing_ms']} ms pacing...")

        idle_deadline: float | None = None
        while True:
            while True:
                try:
                    frame = self.frames.get_nowait()
                except queue.Empty:
                    break
                self._handle_0x8b_rx(frame, chunks, pending, state)
            if pending:
                idx = pending.pop(0)
                chunk_data = chunks[idx]
                if fault and not fault.get("_fired") and idx == fault.get("index"):
                    fault["_fired"] = True
                    mode = fault.get("mode")
                    if mode == "skip":
                        state["fault"] = f"skipped chunk {idx}"
                        print(f"   !! fault: skipping chunk {idx}")
                        continue
                    if mode == "reorder":
                        state["fault"] = f"deferred chunk {idx} to the end"
                        print(f"   !! fault: deferring chunk {idx} to the end")
                        pending.append(idx)
                        continue
                    if mode == "corrupt":
                        chunk_data = bytes(len(chunks[idx]))
                        state["fault"] = f"corrupted chunk {idx} (zeroed)"
                        print(f"   !! fault: corrupting chunk {idx}")
                payload = struct.pack("<BIH", 0x01, total_len, idx) + chunk_data
                self.send_frame(CMD_NEW_GIF_2020, payload)
                state["sent_chunks"] += 1
                time.sleep(state["pacing_ms"] / 1000.0)
                idle_deadline = None
                continue
            if idle_deadline is None:
                idle_deadline = time.monotonic() + settle_s
            remaining = idle_deadline - time.monotonic()
            if remaining <= 0:
                break
            frame = self.wait_frame(timeout=min(remaining, 0.25))
            if frame is not None:
                self._handle_0x8b_rx(frame, chunks, pending, state)

        print(
            f"4) Done: {state['sent_chunks']} chunk write(s) for {state['chunks']} chunk(s), "
            f"retransmit requests={state['retransmit_requests']}, "
            f"device pacing={state['device_pacing_ms']}"
        )
        return state

    def _handle_0x8b_rx(
        self,
        frame: dict,
        chunks: list[bytes],
        pending: list[int],
        state: dict,
    ) -> None:
        state["rx_frames"].append(frame["raw"].hex())
        if frame.get("cmd") != CMD_CHECK:
            print(f"   <- RX {frame['raw'].hex()}")
            return
        acked = frame.get("acked_cmd")
        data = frame.get("data", b"")
        if acked == CMD_NEW_GIF_2020:
            kind, idx = parse_0x8b_ack(data)
            if kind == "retransmit" and idx is not None and 0 <= idx < len(chunks):
                print(f"   <- device requests retransmit of chunk {idx}")
                state["retransmit_requests"].append(idx)
                if idx not in pending:
                    pending.insert(0, idx)  # resend as soon as possible
            else:
                print(f"   <- RX 0x8B ack {frame['raw'].hex()}")
        elif acked == CMD_EXT and len(data) >= 4 and data[0] == EXT_SET_GIF_TYPE:
            interval = struct.unpack_from("<H", data, 2)[0]
            state["device_pacing_ms"] = interval
            print(f"   <- device pacing hint {interval} ms")
            if 0 < interval < 40:
                state["pacing_ms"] = float(interval)
        else:
            print(f"   <- RX {frame['raw'].hex()}")

    def close(self) -> None:
        try:
            if self.proc.stdin and not self.proc.stdin.closed:
                self.proc.stdin.write("QUIT\n")
                self.proc.stdin.flush()
        except Exception:
            pass
        try:
            self.proc.wait(timeout=2)
        except Exception:
            self.proc.kill()


def print_frames(frames: list[dict]) -> None:
    for f in frames:
        extra = ""
        if "json" in f:
            extra = f" json={json.dumps(f['json'], ensure_ascii=False)}"
        elif "acked_cmd" in f:
            extra = (
                f" ack_cmd=0x{f['acked_cmd']:02x}"
                f" status=0x{f['status']:02x}"
                f" data={f['data'].hex()}"
            )
        print(f"<- cmd=0x{f['cmd']:02x} raw={f['raw'].hex()}{extra}")


def run_selftest() -> None:
    # 1. Verify documented RX frames from artifacts/docs.
    f1 = bytes.fromhex("01 07 00 04 BD 55 2F 01 4D 01 02")
    f2 = bytes.fromhex(
        "01 3A 00 04 01 55 7B 0A 09 22 43 6F 6D 6D 61 6E 64 22 3A 09 22 44 65 76 "
        "69 63 65 2F 47 65 74 53 74 6F 72 61 67 65 53 74 61 74 75 73 22 2C 0A 09 "
        "22 46 75 6C 6C 22 3A 09 30 0A 7D B4 10 02"
    )
    parser = StreamFrameParser()
    # Feed split + concatenated bytes to test stream reassembly.
    parsed = parser.feed(f1[:4]) + parser.feed(f1[4:] + f2)
    assert len(parsed) == 2, f"Expected 2 frames, got {len(parsed)}"
    assert parsed[0]["acked_cmd"] == 0xBD and parsed[0]["data"] == bytes([0x2F, 0x01])
    assert parsed[1]["json"] == {"Command": "Device/GetStorageStatus", "Full": 0}

    # 2. Verify frame sizes against drawing.log observations.
    bd_pre = encode_frame(CMD_EXT, bytes([EXT_APP_SEND_GIF_START]))
    assert len(bd_pre) == 8, len(bd_pre)

    blank_df = build_0x8b_display_file([make_test_frame("blank")], speed_ms=100)
    print(f"Blank {PANEL_W}x{PANEL_H} 0x8B display file length: {len(blank_df)} bytes (app log was 29)")
    assert len(blank_df) == 29, f"Expected 29 bytes, got {len(blank_df)}"
    assert blank_df[:6] == bytes.fromhex("25 01 00 64 08 0a")  # 100 ms, 160×128

    start_8b = encode_frame(CMD_NEW_GIF_2020, struct.pack("<BI", 0x00, len(blank_df)))
    assert len(start_8b) == 12, len(start_8b)

    chunk_8b = encode_frame(CMD_NEW_GIF_2020, struct.pack("<BIH", 0x01, len(blank_df), 0) + blank_df)
    assert len(chunk_8b) == len(blank_df) + 14

    anim_df = build_0x8b_display_file(
        [make_test_frame("cross", 0), make_test_frame("blank")], speed_ms=300
    )
    print(f"2-frame {PANEL_W}x{PANEL_H} animation 0x8B display file length: {len(anim_df)} bytes")

    # 3. Verify 0x8B acknowledgement classification and multi-chunk planning.
    assert parse_0x8b_ack(bytes.fromhex("0001")) == ("start", None)
    assert parse_0x8b_ack(bytes.fromhex("010500")) == ("retransmit", 5)
    assert parse_0x8b_ack(b"") == ("unknown", None)

    noise_df = build_0x8b_display_file([make_test_frame("noise")], speed_ms=100)
    noise_chunks = math.ceil(len(noise_df) / CHUNK_SIZE)
    print(f"Noise {PANEL_W}x{PANEL_H} 0x8B display file length: {len(noise_df)} bytes ({noise_chunks} chunks)")
    assert noise_chunks > 1, "noise pattern must exercise multi-chunk transfer"

    # 4. Verify the 0x18 time payload layout against an independent weekday source.
    dt = datetime.datetime(2026, 12, 10, 13, 45, 7)
    time_payload = build_set_system_time_payload(dt)
    assert time_payload[:7] == bytes([26, 20, 12, 10, 13, 45, 7])
    assert time_payload[7] == int(dt.strftime("%w")), "weekday must be Sunday=0"

    print("SELFTEST OK")


def main() -> None:
    ap = argparse.ArgumentParser(description="MiniToo RFCOMM/SPP prototype & test CLI")
    ap.add_argument("--target", default="MiniToo", help="Paired device name substring or MAC (default: MiniToo)")
    ap.add_argument("--channel", type=int, default=None, help="Override RFCOMM channel ID")
    sub = ap.add_subparsers(dest="cmd", required=True)

    sub.add_parser("selftest", help="Run offline codec/framing self-tests")
    sub.add_parser("build-bridge", help="Build or update spp_bridge without connecting to Bluetooth")
    sub.add_parser("devices", help="List paired Bluetooth devices on macOS")
    s_scan = sub.add_parser("scan", help="Scan nearby classic Bluetooth devices")
    s_scan.add_argument("--seconds", type=int, default=8)

    sub.add_parser("ping", help="Send Device/GetStorageStatus over SPP_JSON")

    s_br = sub.add_parser("brightness", help="Set brightness via Channel/SetBrightness")
    s_br.add_argument("value", type=int, help="0..100")

    s_vol = sub.add_parser("vol", help="Query or set volume (0x08/0x09 and 0xBD 0x34/0x35)")
    s_vol.add_argument("value", nargs="?", type=int, default=None)
    s_vol.add_argument("--ext", action="store_true", help="Use 0xBD 0x34/0x35 instead of 0x08/0x09")

    sub.add_parser("mute", help="Hard-mute the device speaker and verify via 0x09 readback")

    sub.add_parser("playstatus", help="Query play status (0x0B)")
    s_play = sub.add_parser("play", help="Set play status (0x0A) or toggle (0xBD 0x36)")
    s_play.add_argument("state", choices=["0", "1", "toggle"])

    s_scr = sub.add_parser("screen", help="Screen on/off/query via 0xBD 0x2F")
    s_scr.add_argument("state", choices=["off", "on", "query"])

    s_draw = sub.add_parser("draw-test", help=f"Send a generated {PANEL_W}x{PANEL_H} test pattern via 0x8B")
    s_draw.add_argument(
        "--pattern",
        choices=["solid", "checker", "cross", "gradient", "blank", "orient", "noise"],
        default="cross",
    )
    s_draw.add_argument("--variant", type=int, default=0)

    s_anim = sub.add_parser("anim-test", help=f"Send a 2-frame {PANEL_W}x{PANEL_H} blinking animation via 0x8B")
    s_anim.add_argument("--speed", type=int, default=300, help="Frame interval in ms")

    s_img = sub.add_parser("send-image", help=f"Send a local image as one {PANEL_W}x{PANEL_H} frame via 0x8B")
    s_img.add_argument("path", type=Path)
    s_img.add_argument("--stretch", action="store_true", help=f"Stretch instead of letterboxing to {PANEL_W}x{PANEL_H}")

    s_anim = sub.add_parser(
        "send-anim",
        help="Send a local image/GIF/video as a multi-frame 0x8B animation",
    )
    s_anim.add_argument("path", type=Path)
    s_anim.add_argument("--frames", type=int, default=24, help="Maximum frames to send (<=255)")
    s_anim.add_argument(
        "--speed",
        default="auto",
        help="Frame interval in ms, or 'auto' to derive it from the source timing",
    )
    s_anim.add_argument("--stretch", action="store_true", help=f"Stretch instead of letterboxing to {PANEL_W}x{PANEL_H}")

    s_sc = sub.add_parser(
        "sys-conf",
        help="Read/modify device system config (Sys/SetConf is a FULL replace)",
    )
    s_sc.add_argument(
        "--set",
        action="append",
        default=[],
        metavar="FIELD=VALUE",
        help="field to change (repeatable); VALUE is parsed as JSON when possible",
    )
    s_sc.add_argument(
        "--cache",
        default=str(Path(__file__).resolve().with_name("device_sys_conf.json")),
        help="full-config cache used as the write base (Sys/SetConf replaces everything)",
    )
    s_sc.add_argument("--no-write", action="store_true", help="only show what would be written")
    s_sc.add_argument(
        "--sync-cache",
        action="store_true",
        help="update the full-config cache from the device read-back (no device write)",
    )

    s_raw = sub.add_parser("raw", help="Send raw command: raw <cmd_hex> [payload_hex]")
    s_raw.add_argument("cmd_hex")
    s_raw.add_argument("payload_hex", nargs="?", default="")

    sub.add_parser("sync", help="Request the device info push (0xBD 0x2B 0x00) and print all frames")
    sub.add_parser("clock-id", help="Query the current clock id (0xBD 0x2A)")

    s_cs = sub.add_parser("clock-select", help="Switch clock via Channel/SetClockSelectId")
    s_cs.add_argument("clock_id", type=int)

    s_cl = sub.add_parser("clock-list", help="Send Channel/DeviceGetMyClock with a ClockList")
    s_cl.add_argument("clock_ids", help="Comma-separated clock ids")

    s_cr = sub.add_parser(
        "clock-reset",
        help="Switch clock via Channel/ResetClock (device-acknowledged; pushes 0xBD 0x2A)",
    )
    s_cr.add_argument("clock_id", type=int)

    s_show = sub.add_parser(
        "clock-show",
        help="Switch the DISPLAY to a clock face (Channel/SetClockSelectId)",
    )
    s_show.add_argument("clock_id", type=int)
    s_show.add_argument(
        "--clock-list",
        default=str(Path(__file__).resolve().with_name("clock_list.json")),
        help="JSON array of known clock ids to register before selecting",
    )
    s_show.add_argument(
        "--no-sync",
        action="store_true",
        help="skip the 0xBD 0x2B device-info sync (and the clock-list handshake)",
    )

    s_rc = sub.add_parser(
        "restore-clock",
        help="Leave slideshow/gallery mode and show a clock face",
    )
    s_rc.add_argument("--clock-id", type=int, default=996, help="clock face to show")
    s_rc.add_argument(
        "--clock-list",
        default=str(Path(__file__).resolve().with_name("clock_list.json")),
        help="JSON array of known clock ids to register first",
    )
    s_rc.add_argument(
        "--full",
        action="store_true",
        help="replay the full 36-frame app connect sequence instead of the minimal recipe",
    )
    s_rc.add_argument(
        "--no-pause",
        action="store_true",
        help="skip the 0x9F hot-pause-file-send step (needed for album slideshow state)",
    )
    s_rc.add_argument(
        "--seq",
        default=str(Path(__file__).resolve().with_name("app_connect_seq.json")),
        help="frame list used by --full",
    )
    s_rc.add_argument("--gap", type=float, default=0.06, help="delay between frames in --full mode")

    s_time = sub.add_parser("time", help="Sync the device clock (0x18); default: this Mac's local time")
    s_time.add_argument("datetime", nargs="?", default=None, help="YYYY-MM-DD HH:MM:SS (local)")

    s_rot = sub.add_parser("rotate", help="Screen direction via 0xBD 0x23 (0..3, or query)")
    s_rot.add_argument("value", choices=["0", "1", "2", "3", "query"])

    s_mir = sub.add_parser("mirror", help="Screen mirror via 0xBD 0x24 (0, 1, or query)")
    s_mir.add_argument("value", choices=["0", "1", "query"])

    s_json = sub.add_parser("json", help="Send an arbitrary SPP_JSON object")
    s_json.add_argument("object", help='JSON object, e.g. \'{"Command":"Sys/GetConf"}\'')

    args = ap.parse_args()

    if args.cmd == "selftest":
        run_selftest()
        return

    bridge = ensure_bridge()
    if args.cmd == "build-bridge":
        print(bridge)
        return
    if args.cmd == "devices":
        subprocess.run([str(bridge), "--list"], check=True)
        return
    if args.cmd == "scan":
        subprocess.run([str(bridge), "--scan", str(args.seconds)], check=True)
        return

    client = SPPClient(args.target, args.channel)
    try:
        print(client.ready_line)
        if args.cmd == "ping":
            wire = client.send_json({"Command": "Device/GetStorageStatus"})
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(1.2))
        elif args.cmd == "brightness":
            wire = client.send_json({"Command": "Channel/SetBrightness", "Brightness": args.value})
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(0.8))
        elif args.cmd == "vol":
            if args.value is None:
                wire = client.send_frame(CMD_EXT, bytes([EXT_APP_GET_VOL])) if args.ext else client.send_frame(CMD_GET_VOL)
            else:
                wire = (
                    client.send_frame(CMD_EXT, bytes([EXT_APP_SET_VOL, args.value & 0xFF]))
                    if args.ext
                    else client.send_frame(CMD_SET_VOL, bytes([args.value & 0xFF]))
                )
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(0.8))
        elif args.cmd == "mute":
            # The device has its own speaker, so phone-side muting does nothing.
            # `0x08` sets the level (the firmware quantises it to 0..15) and `0x09`
            # reads it back; only 0 is guaranteed silent.
            wire = client.send_frame(CMD_SET_VOL, bytes([0]))
            print(f"-> mute {wire.hex()}")
            print_frames(client.drain_frames(0.8))
            wire = client.send_frame(CMD_GET_VOL)
            print(f"-> readback {wire.hex()}")
            frames = client.drain_frames(1.2)
            print_frames(frames)
            silent = any(
                frame.get("acked_cmd") == CMD_GET_VOL and frame.get("data") == b"\x00"
                for frame in frames
            )
            print("MUTED (0x09 -> 0x00)" if silent else "WARNING: readback is not 0, device may still make sound")
        elif args.cmd == "playstatus":
            wire = client.send_frame(CMD_GET_PLAY_STATUS)
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(0.8))
        elif args.cmd == "play":
            if args.state == "toggle":
                wire = client.send_frame(CMD_EXT, bytes([EXT_APP_SET_MUSIC_PLAY_PAUSE]))
            else:
                wire = client.send_frame(CMD_SET_PLAY_STATUS, bytes([int(args.state)]))
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(0.8))
        elif args.cmd == "screen":
            val = {"off": 0, "on": 1, "query": 2}[args.state]
            wire = client.send_frame(CMD_EXT, bytes([EXT_OPEN_SCREEN_CTRL, val]))
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(0.8))
        elif args.cmd == "draw-test":
            df = build_0x8b_display_file([make_test_frame(args.pattern, args.variant)], speed_ms=100)
            client.send_0x8b_display(df)
        elif args.cmd == "anim-test":
            df = build_0x8b_display_file(
                [make_test_frame("cross", 0), make_test_frame("blank")],
                speed_ms=args.speed,
            )
            client.send_0x8b_display(df)
        elif args.cmd == "send-image":
            frames = load_frames_rgb(args.path, max_frames=1, stretch=args.stretch)
            df = build_0x8b_display_file(frames, speed_ms=100)
            client.send_0x8b_display(df)
        elif args.cmd == "send-anim":
            frames = load_frames_rgb(
                args.path,
                max_frames=min(args.frames, 255),
                stretch=args.stretch,
            )
            speed = (
                probe_avg_frame_delay_ms(args.path)
                if args.speed == "auto"
                else int(args.speed)
            )
            df = build_0x8b_display_file(frames, speed_ms=speed or 100)
            client.send_0x8b_display(df)
        elif args.cmd == "sys-conf":
            cache_path = Path(args.cache)
            cache = json.loads(cache_path.read_text()) if cache_path.exists() else {}
            current = read_sys_config(client)
            print(f"device reports: {json.dumps(current, ensure_ascii=False)}")
            merged = dict(cache)
            for item in args.set:
                key, _, raw = item.partition("=")
                if not key or not _:
                    raise SystemExit(f"bad --set item: {item!r} (expected FIELD=VALUE)")
                try:
                    value = json.loads(raw)
                except json.JSONDecodeError:
                    value = raw
                merged[key] = value
                print(f"  {key}: {cache.get(key)!r} -> {value!r}")
            if args.sync_cache:
                for push_name, set_name in SYS_PUSH_TO_SET.items():
                    if push_name in current:
                        merged[set_name] = current[push_name]
                cache_path.write_text(json.dumps(merged, indent=1, ensure_ascii=False) + "\n")
                print(f"cache synced from device: {cache_path}")
            if not args.set or args.no_write:
                print(f"cached full config ({len(merged)} fields): {json.dumps(merged, ensure_ascii=False)}")
            else:
                wire = client.send_json({"Command": "Sys/SetConf", **merged})
                print(f"-> {wire.hex()} (writing {len(merged)} fields)")
                time.sleep(1.5)
                after = read_sys_config(client)
                print(f"device reports: {json.dumps(after, ensure_ascii=False)}")
                changed = {
                    k: (current.get(k), after.get(k))
                    for k in sorted(set(current) | set(after))
                    if current.get(k) != after.get(k)
                }
                print(f"diff: {json.dumps(changed, ensure_ascii=False)}")
                for push_name, set_name in SYS_PUSH_TO_SET.items():
                    if push_name in after:
                        merged[set_name] = after[push_name]
                cache_path.write_text(json.dumps(merged, indent=1, ensure_ascii=False) + "\n")
                print(f"cache updated: {cache_path}")
        elif args.cmd == "raw":
            cmd_byte = int(args.cmd_hex, 16)
            payload = bytes.fromhex(args.payload_hex)
            wire = client.send_frame(cmd_byte, payload)
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(1.0))
        elif args.cmd == "sync":
            wire = client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(3.0))
        elif args.cmd == "clock-id":
            wire = client.send_frame(CMD_EXT, bytes([EXT_GET_CLOCK_ID_INFO]))
            print(f"-> {wire.hex()}")
            frames = client.drain_frames(1.0)
            print_frames(frames)
            for f in frames:
                data = f.get("data", b"")
                if (
                    f.get("cmd") == CMD_CHECK
                    and f.get("acked_cmd") == CMD_EXT
                    and data[:1] == bytes([EXT_GET_CLOCK_ID_INFO])
                    and len(data) >= 5
                ):
                    print(f"current clock id = {struct.unpack_from('<I', data, 1)[0]}")
        elif args.cmd == "clock-show":
            ids = json.loads(Path(args.clock_list).read_text())
            if not args.no_sync:
                client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
                frames = client.drain_frames(2.0)
                print_frames(frames)
                asked = any(
                    (f.get("json") or {}).get("Command") == "Channel/DeviceGetMyClock"
                    for f in frames
                )
                if asked:
                    wire = client.send_json(
                        {"Command": "Channel/DeviceGetMyClock", "ClockList": ids}
                    )
                    print(f"-> {wire.hex()} (registering {len(ids)} clock ids)")
                    print_frames(client.drain_frames(1.0))
            wire = client.send_json(
                {"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id}
            )
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(1.5))
        elif args.cmd == "clock-select":
            wire = client.send_json({"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id})
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(1.5))
        elif args.cmd == "restore-clock":
            if args.full:
                frames = json.loads(Path(args.seq).read_text())
                print(f"replaying {len(frames)} frames from {args.seq}")
                for i, entry in enumerate(frames, 1):
                    wire = client.send_frame(entry["cmd"], bytes.fromhex(entry["payload"]))
                    print(f"[{i}/{len(frames)}] -> {wire.hex()}")
                    time.sleep(args.gap)
                print_frames(client.drain_frames(2.5))
            else:
                ids = json.loads(Path(args.clock_list).read_text())
                if not args.no_pause:
                    wire = client.send_frame(CMD_HOT_PAUSE_FILE_SEND, b"")
                    print(f"-> {wire.hex()} (0x9F hot pause file send)")
                    print_frames(client.drain_frames(0.6))
                client.send_frame(CMD_EXT, bytes([EXT_GET_DEVICE_INFO, 0x00]))
                frames = client.drain_frames(2.0)
                print_frames(frames)
                if any(
                    (f.get("json") or {}).get("Command") == "Channel/DeviceGetMyClock"
                    for f in frames
                ):
                    wire = client.send_json(
                        {"Command": "Channel/DeviceGetMyClock", "ClockList": ids}
                    )
                    print(f"-> {wire.hex()} (registering {len(ids)} clock ids)")
                    print_frames(client.drain_frames(1.0))
                wire = client.send_json(
                    {"Command": "Channel/SetClockSelectId", "ClockId": args.clock_id}
                )
                print(f"-> {wire.hex()}")
                print_frames(client.drain_frames(1.5))
        elif args.cmd == "clock-list":
            ids = [int(x) for x in args.clock_ids.split(",") if x.strip()]
            wire = client.send_json({"Command": "Channel/DeviceGetMyClock", "ClockList": ids})
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(1.5))
        elif args.cmd == "clock-reset":
            wire = client.send_json({"Command": "Channel/ResetClock", "ClockId": args.clock_id})
            print(f"-> {wire.hex()}")
            frames = client.drain_frames(1.5)
            print_frames(frames)
            for f in frames:
                data = f.get("data", b"")
                if f.get("acked_cmd") == CMD_EXT and len(data) >= 5 and data[0] == EXT_GET_CLOCK_ID_INFO:
                    print(f"device clock id = {struct.unpack_from('<I', data, 1)[0]}")
        elif args.cmd == "time":
            dt = (
                datetime.datetime.strptime(args.datetime, "%Y-%m-%d %H:%M:%S")
                if args.datetime
                else datetime.datetime.now()
            )
            wire = client.send_frame(CMD_SET_SYSTEM_TIME, build_set_system_time_payload(dt))
            print(f"-> {wire.hex()} ({dt.isoformat(sep=' ')})")
            print_frames(client.drain_frames(1.0))
        elif args.cmd in ("rotate", "mirror"):
            sub_cmd = EXT_SET_SCREEN_DIR if args.cmd == "rotate" else EXT_SET_SCREEN_MIRROR
            val = 0xFF if args.value == "query" else int(args.value)
            wire = client.send_frame(CMD_EXT, bytes([sub_cmd, val]))
            print(f"-> {wire.hex()}")
            frames = client.drain_frames(1.0)
            print_frames(frames)
            for f in frames:
                data = f.get("data", b"")
                if (
                    f.get("cmd") == CMD_CHECK
                    and f.get("acked_cmd") == CMD_EXT
                    and data[:1] == bytes([sub_cmd])
                    and len(data) >= 2
                ):
                    print(f"{args.cmd} value = {data[1]}")
        elif args.cmd == "json":
            wire = client.send_json(json.loads(args.object))
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(1.5))
    finally:
        client.close()


if __name__ == "__main__":
    main()
