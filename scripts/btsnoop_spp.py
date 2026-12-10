#!/usr/bin/env python3
"""Extract MiniToo SPP frames from an Android btsnoop_hci.log (HCI H4 capture).

The phone-side Bluetooth stack writes btsnoop records for every HCI packet. This
tool reassembles ACL -> L2CAP -> RFCOMM data, then feeds each direction into the
same NewMode frame parser used by minitoo.py, so captured traffic can be compared
byte-for-byte with what our own client sends.

Usage:
    python3 scripts/btsnoop_spp.py <btsnoop_hci.log> [--json out.json] [--tz +8]
"""

from __future__ import annotations

import argparse
import datetime
import json
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minitoo import CMD_CHECK, CMD_JSON, StreamFrameParser  # noqa: E402

BTSNOOP_MAGIC = b"btsnoop\x00"
# btsnoop timestamps are microseconds since 0000-01-01; this is the offset to Unix epoch.
BTSNOOP_EPOCH_OFFSET_US = 0x00DCDDB30F2F8000


def read_records(path: Path):
    data = path.read_bytes()
    if not data.startswith(BTSNOOP_MAGIC):
        raise ValueError(f"{path} is not a btsnoop file")
    _version, _datalink = struct.unpack_from(">II", data, 8)
    off = 16
    while off + 24 <= len(data):
        orig_len, incl_len, flags, _drops, ts = struct.unpack_from(">IIIIQ", data, off)
        off += 24
        payload = data[off : off + incl_len]
        off += incl_len
        yield flags, ts, payload


def to_unix_us(ts: int) -> int:
    return ts - BTSNOOP_EPOCH_OFFSET_US if ts > BTSNOOP_EPOCH_OFFSET_US else ts


def acl_reassembler():
    """Yield (cid, sdu) for complete L2CAP PDUs, tolerating ACL segmentation.

    ACL PB flag: 0b10 = first fragment (carries the L2CAP header), 0b01 = continuation.
    """
    buffers: dict[tuple[int, int], bytearray] = {}

    def feed(direction: int, handle: int, pb: int, acl: bytes):
        key = (direction, handle)
        if pb == 1 and key in buffers:
            buffers[key].extend(acl)
        else:
            buffers[key] = bytearray(acl)
        buf = buffers[key]
        while len(buf) >= 4:
            length, cid = struct.unpack_from("<HH", buf, 0)
            if len(buf) < 4 + length:
                return
            sdu = bytes(buf[4 : 4 + length])
            del buf[: 4 + length]
            yield cid, sdu

    return feed


def parse_rfcomm(sdu: bytes):
    """Return (dlci, control, payload) for an RFCOMM frame, or None if malformed.

    ``payload`` is the information field with the credit octet already removed.
    On Android's stack a UIH frame with P/F set carries a credit octet that is
    *not* counted in the length field, so the data starts one octet later and the
    FCS follows the counted data (verified against real captures).
    """
    if len(sdu) < 4:
        return None
    addr, control = sdu[0], sdu[1]
    length_byte = sdu[2]
    if length_byte & 1:
        length = length_byte >> 1
        header = 3
    else:
        if len(sdu) < 5:
            return None
        length = (length_byte >> 1) | (sdu[3] << 7)
        header = 4
    start = header + 1 if control & 0x10 else header
    if len(sdu) < start + length + 1:
        return None
    return addr >> 2, control, sdu[start : start + length]


def minitoo_frame_at(buf: bytes) -> bool:
    """True when ``buf`` starts with a complete NewMode (0x01 ... 0x02) frame."""
    if len(buf) < 7 or buf[0] != 0x01:
        return False
    length = struct.unpack_from("<H", buf, 1)[0]
    total = length + 4
    if length < 3 or len(buf) < total:
        return False
    return buf[total - 1] == 0x02


def rfcomm_payload(control: int, payload: bytes):
    """Bytes to feed into the MiniToo stream parser, or None for a credit-only frame."""
    return payload or None


def selftest() -> None:
    """Lock in the RFCOMM credit-octet rule with synthetic frames."""
    frame = bytes.fromhex("010500bd2f02f30002")  # BD 2F 02 screen-state query
    # UIH without P/F: information field is exactly the MiniToo frame.
    sdu = bytes([0x0B, 0xEF, (len(frame) << 1) | 1]) + frame + b"\x86"
    dlci, control, payload = parse_rfcomm(sdu)
    assert (dlci, control, payload) == (2, 0xEF, frame), (dlci, control, payload.hex())
    # UIH with P/F: credit octet precedes the data and is not counted in length.
    sdu = bytes([0x0B, 0xFF, (len(frame) << 1) | 1, 0x03]) + frame + b"\x86"
    dlci, control, payload = parse_rfcomm(sdu)
    assert (dlci, control, payload) == (2, 0xFF, frame), (dlci, control, payload.hex())
    # Credit-only frame carries no data.
    dlci, control, payload = parse_rfcomm(bytes([0x0B, 0xFF, 0x01, 0x02, 0x86]))
    assert rfcomm_payload(control, payload) is None
    # Two concatenated frames in one information field must both be recovered.
    frames = StreamFrameParser().feed(frame + frame)
    assert len(frames) == 2 and all(f["cmd"] == 0xBD for f in frames)
    assert minitoo_frame_at(frame) and not minitoo_frame_at(b"\x03" + frame)
    print("BTSNOOP PARSE OK")


def describe(frame: dict) -> str:
    if frame["cmd"] == CMD_JSON and "json" in frame:
        return f"JSON {json.dumps(frame['json'], ensure_ascii=False)}"
    if frame["cmd"] == CMD_CHECK:
        data = frame.get("data", b"")
        return (
            f"ACK cmd=0x{frame['acked_cmd']:02x} status=0x{frame['status']:02x} "
            f"data={data.hex()}"
        )
    return f"cmd=0x{frame['cmd']:02x} payload={frame['payload'].hex()}"


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("path", type=Path, nargs="?", help="btsnoop_hci.log extracted from a bugreport")
    ap.add_argument("--json", type=Path, default=None, help="Write all decoded frames as JSON")
    ap.add_argument("--tz", type=float, default=8.0, help="UTC offset in hours for display")
    ap.add_argument("--all-dlci", action="store_true", help="Include RFCOMM DLCI 0 (control channel)")
    ap.add_argument("--selftest", action="store_true", help="Run the synthetic parser self-test")
    args = ap.parse_args()

    if args.selftest:
        selftest()
        return
    if args.path is None:
        ap.error("path is required unless --selftest is given")

    tz = datetime.timezone(datetime.timedelta(hours=args.tz))
    feed = acl_reassembler()
    # One frame parser per (direction, DLCI): mixing RFCOMM channels would desync framing.
    parsers: dict[tuple[int, int], StreamFrameParser] = {}
    out: list[dict] = []
    stats = {"records": 0, "acl": 0, "rfcomm": 0, "frames": 0}
    dlci_counts: dict[tuple[int, int], int] = {}

    for flags, ts, packet in read_records(args.path):
        stats["records"] += 1
        if not packet or packet[0] != 0x02 or len(packet) < 5:
            continue  # only ACL data carries SPP payload
        stats["acl"] += 1
        direction = 1 if flags & 0x01 else 0  # 0 = phone -> controller, 1 = received
        handle_flags = struct.unpack_from("<H", packet, 1)[0]
        handle = handle_flags & 0x0FFF
        pb = (handle_flags >> 12) & 0x03
        acl_len = struct.unpack_from("<H", packet, 3)[0]
        acl = packet[5 : 5 + acl_len]
        for cid, sdu in feed(direction, handle, pb, acl):
            if cid < 0x0040:
                continue  # L2CAP signalling / ATT, not RFCOMM
            parsed = parse_rfcomm(sdu)
            if not parsed:
                continue
            dlci, control, raw_payload = parsed
            if dlci == 0 and not args.all_dlci:
                continue
            payload = rfcomm_payload(control, raw_payload)
            if payload is None:
                continue
            stats["rfcomm"] += 1
            dlci_counts[(direction, dlci)] = dlci_counts.get((direction, dlci), 0) + 1
            parser = parsers.setdefault((direction, dlci), StreamFrameParser())
            for frame in parser.feed(payload):
                stats["frames"] += 1
                when = datetime.datetime.fromtimestamp(to_unix_us(ts) / 1e6, tz=tz)
                entry = {
                    "time": when.isoformat(timespec="milliseconds"),
                    "direction": "APP->DEV" if direction == 0 else "DEV->APP",
                    "dlci": dlci,
                    "cmd": frame["cmd"],
                    "raw": frame["raw"].hex(),
                    "decoded": describe(frame),
                }
                out.append(entry)
                print(f"{entry['time']} {entry['direction']} {entry['decoded']}")

    print(
        f"\nrecords={stats['records']} acl={stats['acl']} rfcomm={stats['rfcomm']} "
        f"minitoo_frames={stats['frames']}",
        file=sys.stderr,
    )
    for (direction, dlci), count in sorted(dlci_counts.items()):
        label = "APP->DEV" if direction == 0 else "DEV->APP"
        print(f"  {label} dlci={dlci} rfcomm_frames={count}", file=sys.stderr)
    if args.json:
        args.json.write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n")
        print(f"wrote {args.json}", file=sys.stderr)


if __name__ == "__main__":
    main()
