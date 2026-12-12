"""Passive key-event listener for the MiniToo.

Connects over SPP and prints every frame the device sends, with timestamps.
The device only ever speaks in 0x04 ack frames plus JSON requests, so anything
that is NOT one of those is interesting.

Usage: python3 scripts/listen_keys.py [seconds]
"""

import queue
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import StreamFrameParser  # noqa: E402


def main() -> None:
    seconds = int(sys.argv[1]) if len(sys.argv) > 1 else 90
    bridge = Path(__file__).resolve().parent / "bin" / "spp_bridge"
    target = "b1-21-81-3e-da-a2"

    proc = subprocess.Popen(
        [str(bridge), "--connect", target, "--channel", "1"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        bufsize=1,
    )

    # Wait for READY.
    deadline = time.time() + 20
    while time.time() < deadline:
        line = proc.stdout.readline()
        if line.startswith("READY"):
            print(f"[ready] {line.strip()}", flush=True)
            break
        if line.startswith("CLOSED"):
            print("closed before ready", flush=True)
            return

    parser = StreamFrameParser()
    start = time.monotonic()
    frames: list[tuple[float, bytes]] = []

    print(f"listening for {seconds}s — press the keys now\n", flush=True)
    try:
        while time.monotonic() - start < seconds:
            # Non-blocking readline via select.
            import select

            ready, _, _ = select.select([proc.stdout], [], [], 0.5)
            if not ready:
                continue
            line = proc.stdout.readline()
            if not line:
                break
            line = line.strip()
            if line.startswith("CLOSED"):
                print("link closed", flush=True)
                break
            if not line.startswith("RX "):
                continue
            try:
                data = bytes.fromhex(line[3:].strip())
            except ValueError:
                continue
            for frame in parser.feed(data):
                t = time.monotonic() - start
                frames.append((t, frame))
                # Classify: cmd 0x04 = ack-shaped; everything else is novel.
                cmd = frame[0] if frame else 0
                tag = "ACK" if cmd == 0x04 else "NOVEL"
                print(
                    f"[{t:6.2f}s] {tag} cmd=0x{cmd:02x} "
                    f"payload={frame[1:].hex() if len(frame) > 1 else ''}",
                    flush=True,
                )
    except KeyboardInterrupt:
        print("\ninterrupted", flush=True)
    finally:
        try:
            proc.stdin.write("QUIT\n")
            proc.stdin.flush()
        except Exception:
            pass
        proc.kill()
        proc.wait()

    print(f"\n--- summary: {len(frames)} frames in {seconds}s ---", flush=True)
    novel = [(t, f) for t, f in frames if f and f[0] != 0x04]
    if novel:
        print(f"NON-ACK frames: {len(novel)}", flush=True)
        for t, f in novel:
            print(f"  [{t:6.2f}s] {f.hex()}", flush=True)
    else:
        print("No non-ACK frames. Every device frame was ack-shaped.", flush=True)


if __name__ == "__main__":
    main()
