#!/usr/bin/env python3
"""Dump the current Android UI hierarchy and list interactive nodes.

Usage: python3 scripts/ui_dump.py [--serial S] [--all] [--grep TEXT]
"""
from __future__ import annotations
import argparse
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

ap = argparse.ArgumentParser()
ap.add_argument("--serial", default=None)
ap.add_argument("--all", action="store_true", help="include non-clickable nodes")
ap.add_argument("--grep", default=None)
args = ap.parse_args()

adb = ["adb"] + (["-s", args.serial] if args.serial else [])
subprocess.run(adb + ["shell", "uiautomator", "dump", "/sdcard/ui.xml"], check=True,
               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
xml = subprocess.run(adb + ["shell", "cat", "/sdcard/ui.xml"], check=True,
                     capture_output=True).stdout.decode("utf-8", "ignore")
root = ET.fromstring(xml)


def walk(node, depth=0):
    text = node.get("text") or ""
    desc = node.get("content-desc") or ""
    rid = node.get("resource-id") or ""
    clickable = node.get("clickable") == "true"
    bounds = node.get("bounds") or ""
    if args.all or clickable or text or desc:
        if not args.grep or args.grep.lower() in (text + desc + rid).lower():
            print(f"{'  ' * depth}{'[C]' if clickable else '   '} text={text!r} desc={desc!r} "
                  f"id={rid.split('/')[-1]!r} bounds={bounds}")
    for child in node:
        walk(child, depth + 1)


walk(root)
