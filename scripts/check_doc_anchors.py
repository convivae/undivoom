#!/usr/bin/env python3
"""Check that every in-page link (`](#anchor)`) in the docs resolves to a heading.

Reproduces GitHub's anchor algorithm (github-slugger): lowercase, trim, drop
every Unicode punctuation / symbol / control character, keep `-` and `_`, then
turn *each* space into a hyphen (spaces are not collapsed, so two spaces in a
heading yield `--` in the anchor).

Usage:
    python3 scripts/check_doc_anchors.py            # docs/ + *.md
    python3 scripts/check_doc_anchors.py -v         # also print every anchor

Exit status is 1 when a link is broken, so it can gate a commit.
"""

from __future__ import annotations

import re
import sys
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

HEADING_RE = re.compile(r"^(#{1,6})\s+(.+?)\s*$", re.M)
LINK_RE = re.compile(r"\]\(#([^)]+)\)")


def slug(text: str) -> str:
    out: list[str] = []
    for ch in text:
        if ch in "-_":
            out.append(ch)
            continue
        category = unicodedata.category(ch)
        if category[0] in ("P", "S", "C"):
            continue
        out.append(ch)
    return "".join(out).lower().strip().replace(" ", "-")


def headings(text: str) -> set[str]:
    # Strip inline code / emphasis markers so `Channel/SetLock` slugifies like GitHub does.
    found = set()
    for match in HEADING_RE.finditer(text):
        raw = match.group(2)
        raw = re.sub(r"[`*_]{1,3}", "", raw) if raw.startswith(("`", "*", "_")) else raw
        found.add(slug(raw))
    return found


def main() -> int:
    verbose = "-v" in sys.argv[1:]
    files = sorted(p for p in ROOT.rglob("*.md") if "artifacts" not in p.parts)
    broken_total = 0
    for path in files:
        text = path.read_text(encoding="utf-8")
        links = LINK_RE.findall(text)
        if not links:
            continue
        available = headings(text)
        broken = sorted({link for link in links if link not in available})
        rel = path.relative_to(ROOT)
        if verbose:
            for link in sorted(set(links)):
                mark = "ok  " if link in available else "BROKEN"
                print(f"  {mark} {rel}#{link}")
        for link in broken:
            print(f"BROKEN {rel}#{link}")
        broken_total += len(broken)
        if not broken:
            print(f"ok   {rel} ({len(set(links))} anchors)")
    return 1 if broken_total else 0


if __name__ == "__main__":
    sys.exit(main())
