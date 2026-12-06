#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Extract English UI strings (dialogs, menus, string tables) from windres dumps."""
from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

LITERAL = re.compile(r'L?"((?:[^"\\]|\\.)*)"')
SKIP_STRINGS = {
    "MS Shell Dlg", "MS Shell Dlg 2", "MS Sans Serif", "Segoe UI", "Tahoma",
    "BUTTON", "STATIC", "EDIT", "COMBOBOX", "LISTBOX", "SCROLLBAR",
    "SysListView32", "SysTreeView32", "SysTabControl32", "msctls_progress32",
}
DIALOG = re.compile(r"^\s*(\d+)\s+(DIALOG|DIALOGEX)\b")
MENU = re.compile(r"^\s*(\d+)\s+(MENU|MENUEX)\b")
STRING = re.compile(r"^\s*(\d+)\s+L\"")
JAPANESE = re.compile(r"[\u3040-\u30ff]")


def decode_rc(value: str) -> str:
    out = []
    i = 0
    while i < len(value):
        if value[i] == "\\":
            if i + 1 >= len(value):
                out.append("\\")
                break
            marker = value[i + 1]
            if marker == "x" and i + 5 < len(value):
                try:
                    out.append(chr(int(value[i + 2:i + 6], 16)))
                    i += 6
                    continue
                except ValueError:
                    pass
            if marker in "01234567" and i + 3 < len(value):
                try:
                    out.append(chr(int(value[i + 1:i + 4], 8)))
                    i += 4
                    continue
                except ValueError:
                    pass
            mapping = {"n": "\n", "r": "\r", "t": "\t", '"': '"', "\\": "\\"}
            out.append(mapping.get(marker, marker))
            i += 2
            continue
        out.append(value[i])
        i += 1
    return "".join(out)


def useful(text: str) -> bool:
    if len(text.strip()) < 2 or len(text) > 400:
        return False
    if JAPANESE.search(text):
        return False
    if not re.search(r"[A-Za-z]", text):
        return False
    if text.strip() in ("...", ".."):
        return False
    if re.match(r"^[-+]?\d+(\.\d+)?$", text.strip()):
        return False
    if "\\" in text and len(text) > 120:
        return False
    return True


def parse_rc(path: Path, module: str):
    section = ""
    dialog_id = ""
    menu_id = ""
    result = []
    for raw_line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw_line.strip()
        match = DIALOG.match(raw_line)
        if match:
            section = "dialog"
            dialog_id = match.group(1)
            continue
        match = MENU.match(raw_line)
        if match:
            section = "menu"
            menu_id = match.group(1)
            continue
        if line.upper() == "STRINGTABLE":
            section = "string"
            continue
        if line.upper() == "END":
            section = ""
            continue
        if section not in ("dialog", "menu", "string"):
            continue
        for match in LITERAL.finditer(line):
            text = decode_rc(match.group(1))
            if text in SKIP_STRINGS or not useful(text):
                continue
            context = section
            if section == "dialog":
                context = f"dialog:{dialog_id}"
            elif section == "menu":
                context = f"menu:{menu_id}"
            result.append({"source": text, "module": module, "context": context})
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--rc", action="append", required=True, help="module=path/to.rc")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    seen = {}
    for item in args.rc:
        module, path = item.split("=", 1)
        for record in parse_rc(Path(path), module):
            key = record["source"]
            if key not in seen:
                seen[key] = record
    records = sorted(seen.values(), key=lambda item: (item["module"], item["source"]))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps({"schema": 1, "sources": records}, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"extracted {len(records)} unique English UI strings -> {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
