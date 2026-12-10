#!/usr/bin/env python3
"""MiniToo RFCOMM/SPP protocol test harness for macOS."""

from __future__ import annotations

import argparse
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

CMD_JSON = 0x01
CMD_CHECK = 0x04
CMD_CHANGE_MODE = 0x05
CMD_SET_VOL = 0x08
CMD_GET_VOL = 0x09
CMD_SET_PLAY_STATUS = 0x0A
CMD_GET_PLAY_STATUS = 0x0B
CMD_LIGHT_CURRENT_LEVEL = 0x31
CMD_LIGHT_ADJUST_LEVEL = 0x32
CMD_SET_BOX_MODE = 0x45
CMD_GET_BOX_MODE = 0x46
CMD_SET_SYSTEM_BRIGHT = 0x74
CMD_NEW_GIF_2020 = 0x8B
CMD_LOCAL_PICTURE = 0x8F
CMD_EXT = 0xBD

EXT_SET_GIF_TYPE = 0x13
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


def build_0x8b_display_file(frames_rgb: list[bytes], speed_ms: int = 100, text: str = "") -> bytes:
    """Build T3/c.f() 0x25 Zstandard display file for 128x128 RGB888 frames."""
    if not frames_rgb:
        raise ValueError("frames_rgb cannot be empty")
    expected_frame_len = 128 * 128 * 3
    for idx, f in enumerate(frames_rgb):
        if len(f) != expected_frame_len:
            raise ValueError(f"Frame {idx} must be {expected_frame_len} bytes, got {len(f)}")
    speed_clamped = max(25, min(65535, int(speed_ms)))
    raw = b"".join(frames_rgb)
    compressed = zstd_compress_17(raw)
    if len(compressed) > ZSTD_MAX_BYTES:
        raise ValueError(f"Zstd output {len(compressed)} exceeds {ZSTD_MAX_BYTES} byte limit")
    header = struct.pack(">BBHBB", 0x25, len(frames_rgb), speed_clamped, 8, 8)
    out = header + struct.pack(">I", len(compressed)) + compressed
    if text:
        tb = text.encode("utf-8")
        out += struct.pack(">I", len(tb)) + tb
    return out


def make_test_frame(pattern: str, variant: int = 0) -> bytes:
    """Generate a 128x128 flat row-major RGB888 test frame."""
    buf = bytearray(128 * 128 * 3)
    for y in range(128):
        for x in range(128):
            i = (y * 128 + x) * 3
            if pattern == "blank":
                r, g, b = 0, 0, 0
            elif pattern == "solid":
                colors = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)]
                r, g, b = colors[variant % len(colors)]
            elif pattern == "checker":
                on = ((x // 16) + (y // 16) + variant) % 2 == 0
                r, g, b = (255, 140, 0) if on else (10, 20, 40)
            elif pattern == "cross":
                if abs(x - 64) < 3 or abs(y - 64) < 3:
                    r, g, b = (255, 0, 60) if variant % 2 == 0 else (0, 220, 255)
                elif x < 4 or x >= 124 or y < 4 or y >= 124:
                    r, g, b = (255, 255, 255)
                else:
                    r, g, b = (0, 0, 0)
            else:  # gradient
                r = (x * 2 + variant * 60) % 256
                g = (y * 2) % 256
                b = 180
            buf[i] = r
            buf[i + 1] = g
            buf[i + 2] = b
    return bytes(buf)


def load_image_128_rgb(path: Path) -> bytes:
    """Convert any image readable by macOS sips into 128x128 RGB888 bytes."""
    with tempfile.TemporaryDirectory() as td:
        bmp_path = Path(td) / "out.bmp"
        subprocess.run(
            ["sips", "-s", "format", "bmp", "-z", "128", "128", str(path), "--out", str(bmp_path)],
            capture_output=True,
            check=True,
        )
        bmp = bmp_path.read_bytes()
    pixel_offset = struct.unpack_from("<I", bmp, 10)[0]
    width, height = struct.unpack_from("<ii", bmp, 18)
    bpp = struct.unpack_from("<H", bmp, 28)[0]
    if abs(width) != 128 or abs(height) != 128 or bpp not in (24, 32):
        raise RuntimeError(f"Unexpected BMP format: {width}x{height} bpp={bpp}")
    bytes_per_px = bpp // 8
    row_stride = ((128 * bytes_per_px + 3) // 4) * 4
    top_down = height < 0
    rgb = bytearray(128 * 128 * 3)
    for y in range(128):
        src_y = y if top_down else (127 - y)
        row_start = pixel_offset + src_y * row_stride
        for x in range(128):
            p = row_start + x * bytes_per_px
            b, g, r = bmp[p], bmp[p + 1], bmp[p + 2]
            dst = (y * 128 + x) * 3
            rgb[dst] = r
            rgb[dst + 1] = g
            rgb[dst + 2] = b
    return bytes(rgb)


def ensure_bridge() -> Path:
    if not BRIDGE_BIN.exists() or BRIDGE_SRC.stat().st_mtime > BRIDGE_BIN.stat().st_mtime:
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
    return BRIDGE_BIN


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

    def send_0x8b_display(self, display_file: bytes, pacing_ms: float = 10.0) -> None:
        print(f"1) Sending 0xBD 0x31 pre-start (8 bytes)...")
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
        print(f"   <- ACK status=0x{ack['status']:02x} data={ack['data'].hex()}")
        if ack["status"] != 0x55 or not ack["data"] or ack["data"][0] != 0x00:
            raise RuntimeError(f"Unexpected 0x8B start ACK: {ack['raw'].hex()}")

        total_chunks = math.ceil(total_len / CHUNK_SIZE)
        chunks = [
            display_file[i * CHUNK_SIZE : (i + 1) * CHUNK_SIZE]
            for i in range(total_chunks)
        ]
        print(f"3) Sending {total_chunks} chunk(s)...")
        for idx, chunk in enumerate(chunks):
            payload = struct.pack("<BIH", 0x01, total_len, idx) + chunk
            self.send_frame(CMD_NEW_GIF_2020, payload)
            time.sleep(pacing_ms / 1000.0)

        # Handle any retransmission requests or BD/13 pacing ACKs briefly.
        deadline = time.monotonic() + 1.5
        while time.monotonic() < deadline:
            f = self.wait_frame(timeout=0.3)
            if not f:
                break
            print(f"   <- RX {f['raw'].hex()}")
            if (
                f.get("cmd") == CMD_CHECK
                and f.get("acked_cmd") == CMD_NEW_GIF_2020
                and len(f.get("data", b"")) >= 3
                and f["data"][0] == 0x01
            ):
                req_idx = struct.unpack_from("<H", f["data"], 1)[0]
                if req_idx < len(chunks):
                    print(f"   -> Retransmitting chunk {req_idx}")
                    payload = struct.pack("<BIH", 0x01, total_len, req_idx) + chunks[req_idx]
                    self.send_frame(CMD_NEW_GIF_2020, payload)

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
    print(f"Blank 128x128 0x8B display file length: {len(blank_df)} bytes (app log was 29)")
    assert len(blank_df) == 29, f"Expected 29 bytes, got {len(blank_df)}"
    assert blank_df[0] == 0x25 and blank_df[1] == 1 and blank_df[4:6] == b"\x08\x08"

    start_8b = encode_frame(CMD_NEW_GIF_2020, struct.pack("<BI", 0x00, len(blank_df)))
    assert len(start_8b) == 12, len(start_8b)

    chunk_8b = encode_frame(CMD_NEW_GIF_2020, struct.pack("<BIH", 0x01, len(blank_df), 0) + blank_df)
    assert len(chunk_8b) == len(blank_df) + 14

    anim_df = build_0x8b_display_file(
        [make_test_frame("cross", 0), make_test_frame("blank")], speed_ms=300
    )
    print(f"2-frame 128x128 animation 0x8B display file length: {len(anim_df)} bytes")
    print("SELFTEST OK")


def main() -> None:
    ap = argparse.ArgumentParser(description="MiniToo RFCOMM/SPP prototype & test CLI")
    ap.add_argument("--target", default="MiniToo", help="Paired device name substring or MAC (default: MiniToo)")
    ap.add_argument("--channel", type=int, default=None, help="Override RFCOMM channel ID")
    sub = ap.add_subparsers(dest="cmd", required=True)

    sub.add_parser("selftest", help="Run offline codec/framing self-tests")
    sub.add_parser("devices", help="List paired Bluetooth devices on macOS")
    s_scan = sub.add_parser("scan", help="Scan nearby classic Bluetooth devices")
    s_scan.add_argument("--seconds", type=int, default=8)

    sub.add_parser("ping", help="Send Device/GetStorageStatus over SPP_JSON")

    s_br = sub.add_parser("brightness", help="Set brightness via Channel/SetBrightness")
    s_br.add_argument("value", type=int, help="0..100")

    s_vol = sub.add_parser("vol", help="Query or set volume (0x08/0x09 and 0xBD 0x34/0x35)")
    s_vol.add_argument("value", nargs="?", type=int, default=None)
    s_vol.add_argument("--ext", action="store_true", help="Use 0xBD 0x34/0x35 instead of 0x08/0x09")

    sub.add_parser("playstatus", help="Query play status (0x0B)")
    s_play = sub.add_parser("play", help="Set play status (0x0A) or toggle (0xBD 0x36)")
    s_play.add_argument("state", choices=["0", "1", "toggle"])

    s_scr = sub.add_parser("screen", help="Screen on/off/query via 0xBD 0x2F")
    s_scr.add_argument("state", choices=["off", "on", "query"])

    s_draw = sub.add_parser("draw-test", help="Send a generated 128x128 test pattern via 0x8B")
    s_draw.add_argument("--pattern", choices=["solid", "checker", "cross", "gradient", "blank"], default="cross")
    s_draw.add_argument("--variant", type=int, default=0)

    s_anim = sub.add_parser("anim-test", help="Send a 2-frame 128x128 blinking animation via 0x8B")
    s_anim.add_argument("--speed", type=int, default=300, help="Frame interval in ms")

    s_img = sub.add_parser("send-image", help="Resize and send an image file via 0x8B")
    s_img.add_argument("path", type=Path)

    s_raw = sub.add_parser("raw", help="Send raw command: raw <cmd_hex> [payload_hex]")
    s_raw.add_argument("cmd_hex")
    s_raw.add_argument("payload_hex", nargs="?", default="")

    args = ap.parse_args()

    if args.cmd == "selftest":
        run_selftest()
        return

    bridge = ensure_bridge()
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
            rgb = load_image_128_rgb(args.path)
            df = build_0x8b_display_file([rgb], speed_ms=100)
            client.send_0x8b_display(df)
        elif args.cmd == "raw":
            cmd_byte = int(args.cmd_hex, 16)
            payload = bytes.fromhex(args.payload_hex)
            wire = client.send_frame(cmd_byte, payload)
            print(f"-> {wire.hex()}")
            print_frames(client.drain_frames(1.0))
    finally:
        client.close()


if __name__ == "__main__":
    main()
