#!/usr/bin/env python3
"""Differential test: Rust core vs the hardware-verified Python harness.

Both sides emit protocol vectors for the same operations against the same inputs.
Any difference means the Rust core would put different bytes on the wire than the
implementation that was confirmed on the device — which is the one failure mode
unit tests cannot catch, because a golden test only checks what someone thought to
assert.

    python3 scripts/diff_core.py              # build + compare
    python3 scripts/diff_core.py --verbose    # show every vector
    python3 scripts/diff_core.py --keep DIR   # keep inputs and outputs for inspection

Exit status is 1 when any vector differs, so it can gate a commit.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO = shutil.which("cargo") or "/opt/homebrew/opt/rustup/bin/cargo"

# Deterministic so both sides compress identical input.
FRAME_W, FRAME_H = 160, 128


def make_inputs(directory: Path) -> None:
    """Write the shared inputs both emitters read."""
    raw = bytes((i * 7) % 256 for i in range(FRAME_W * FRAME_H * 3))
    (directory / "frame.rgb").write_bytes(raw)

    # A small JPEG: any valid file works, both sides read the same bytes.
    subprocess.run(
        [
            "ffmpeg", "-y", "-loglevel", "error",
            "-f", "lavfi", "-i", f"color=c=magenta:s={FRAME_W}x{FRAME_H}",
            "-frames:v", "1", "-q:v", "5",
            str(directory / "photo.jpg"),
        ],
        check=True,
    )


def parse(output: str, source: str) -> dict[str, tuple[str, str]]:
    vectors: dict[str, tuple[str, str]] = {}
    for line in output.splitlines():
        parts = line.split("\t")
        if len(parts) != 3:
            if line.strip():
                print(f"  ! {source}: unparsable line: {line[:80]!r}", file=sys.stderr)
            continue
        name, kind, value = parts
        if name in vectors:
            raise SystemExit(f"{source}: duplicate vector {name}")
        vectors[name] = (kind, value)
    return vectors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--verbose", action="store_true", help="print every vector")
    parser.add_argument("--keep", type=Path, help="keep inputs and outputs in this directory")
    parser.add_argument("--filter", help="only compare vectors whose name contains this")
    args = parser.parse_args()

    workdir = args.keep or Path(tempfile.mkdtemp(prefix="divoom-diff-"))
    workdir.mkdir(parents=True, exist_ok=True)

    try:
        make_inputs(workdir)

        print("building the Rust emitter ...", file=sys.stderr)
        rust_run = subprocess.run(
            [CARGO, "run", "-q", "-p", "divoom-core", "--example", "emit_vectors", "--", str(workdir)],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if rust_run.returncode != 0:
            print(rust_run.stderr, file=sys.stderr)
            raise SystemExit("Rust emitter failed to build or run")
        rust = parse(rust_run.stdout, "rust")

        print("running the Python emitter ...", file=sys.stderr)
        py_run = subprocess.run(
            [sys.executable, str(ROOT / "scripts" / "emit_vectors.py"), str(workdir)],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if py_run.returncode != 0:
            print(py_run.stderr, file=sys.stderr)
            raise SystemExit("Python emitter failed")
        python = parse(py_run.stdout, "python")

        (workdir / "rust.txt").write_text(rust_run.stdout)
        (workdir / "python.txt").write_text(py_run.stdout)

        names = sorted(set(rust) | set(python))
        if args.filter:
            names = [n for n in names if args.filter in n]

        only_rust = [n for n in names if n not in python]
        only_python = [n for n in names if n not in rust]
        differing = [n for n in names if n in rust and n in python and rust[n] != python[n]]
        kind_mismatch = [n for n in names if n in rust and n in python and rust[n][0] != python[n][0]]

        if args.verbose:
            for name in names:
                mark = "ok  " if name in rust and name in python and rust[name] == python[name] else "DIFF"
                value = rust.get(name, python.get(name, ("?", "?")))[1]
                print(f"  {mark} {name} {value[:60]}")

        print()
        print(f"vectors: {len(names)} compared")
        for name in only_rust:
            print(f"  ONLY IN RUST   {name}")
        for name in only_python:
            print(f"  ONLY IN PYTHON {name}")
        for name in kind_mismatch:
            print(f"  KIND MISMATCH  {name}: rust={rust[name][0]} python={python[name][0]}")
        for name in differing:
            if name in kind_mismatch:
                continue
            r, p = rust[name][1], python[name][1]
            print(f"  DIFFERS        {name}")
            print(f"      rust  : {r[:120]}{'...' if len(r) > 120 else ''}")
            print(f"      python: {p[:120]}{'...' if len(p) > 120 else ''}")
            # Report the first differing byte offset to localise the bug.
            if all(c in "0123456789abcdef" for c in r[:4] + p[:4]):
                for i, (a, b) in enumerate(zip(r, p)):
                    if a != b:
                        print(f"      first difference at byte {i // 2} (hex offset {i})")
                        break
                else:
                    print(f"      lengths differ: rust={len(r) // 2} python={len(p) // 2} bytes")

        bad = len(only_rust) + len(only_python) + len(differing)
        print()
        if bad:
            print(f"FAILED: {bad} vector(s) disagree")
            print(f"inputs and outputs kept in {workdir}")
            return 1
        print(f"OK: all {len(names)} vectors are byte-identical")
        if not args.keep:
            shutil.rmtree(workdir, ignore_errors=True)
        return 0
    except SystemExit:
        raise
    except Exception:
        print(f"inputs kept in {workdir}", file=sys.stderr)
        raise


if __name__ == "__main__":
    os.environ.setdefault("PATH", "")
    sys.exit(main())
