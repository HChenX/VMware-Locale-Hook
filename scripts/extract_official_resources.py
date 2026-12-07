#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Extract official Chinese dialog/menu/string resources and pair them with the
current English resources.

Resource IDs are used only as build-time hints.  Every pair is emitted as an
English source -> Chinese target translation, which is what the runtime text
bridge actually consumes.  No VMware DLL is shipped or loaded at runtime.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

try:
    import pefile
except ImportError:  # pragma: no cover - build-time tool only
    pefile = None

RT_STRING = 6
RT_MENU = 4
RT_DIALOG = 5


def entries(pe, type_id):
    result = []
    if not hasattr(pe, "DIRECTORY_ENTRY_RESOURCE"):
        return result
    for type_entry in pe.DIRECTORY_ENTRY_RESOURCE.entries:
        if type_entry.struct.Id != type_id:
            continue
        for name_entry in type_entry.directory.entries:
            if getattr(name_entry, "name", None) is not None:
                name = name_entry.name.string.decode("utf-16le", "replace")
            else:
                name = str(name_entry.struct.Id)
            for lang_entry in name_entry.directory.entries:
                data = lang_entry.data.struct
                result.append((name, pe.get_data(data.OffsetToData, data.Size)))
    return result


def read_sz(data, off):
    end = off
    while end + 1 < len(data) and data[end:end + 2] != b"\x00\x00":
        end += 2
    return data[off:end].decode("utf-16le", "replace"), min(end + 2, len(data))


def parse_string_table(data):
    out = []
    off = 0
    while off + 2 <= len(data):
        length = struct.unpack_from("<H", data, off)[0]
        off += 2
        out.append(data[off:off + length * 2].decode("utf-16le", "replace"))
        off += length * 2
    return out


def parse_menu(data):
    labels = []
    off = 0
    if len(data) < 4:
        return labels
    version, header = struct.unpack_from("<HH", data, 0)
    off = 4
    if version == 0 and header == 0:
        while off + 4 <= len(data):
            flags, _mid = struct.unpack_from("<HH", data, off)
            off += 4
            text, off = read_sz(data, off)
            labels.append((flags, text))
    return labels


def parse_dialog(data):
    out = {"title": "", "items": []}
    if len(data) < 18:
        return out
    version, signature = struct.unpack_from("<HH", data, 0)
    if version != 1 or signature != 0xFFFF:
        return out
    off = 4
    _help, _exstyle, _style = struct.unpack_from("<III", data, off)
    off += 12
    count, _x, _y, _cx, _cy = struct.unpack_from("<hhhhh", data, off)
    off += 10
    for key in ("menu", "class", "title"):
        kind = struct.unpack_from("<H", data, off)[0]
        if kind == 0:
            off += 2
        elif kind == 0xFFFF:
            off += 4
        else:
            text, off = read_sz(data, off)
            if key == "title":
                out["title"] = text
    if off % 4:
        off += 4 - (off % 4)
    for _ in range(count):
        if off + 24 > len(data):
            break
        _help, _exstyle, _style = struct.unpack_from("<III", data, off)
        off += 12
        x, y, cx, cy, cid = struct.unpack_from("<hhhhI", data, off)
        off += 12
        kind = struct.unpack_from("<H", data, off)[0]
        cls = ""
        if kind == 0:
            off += 2
        elif kind == 0xFFFF:
            cls = "#" + str(struct.unpack_from("<H", data, off + 2)[0])
            off += 4
        else:
            cls, off = read_sz(data, off)
        kind = struct.unpack_from("<H", data, off)[0]
        text = ""
        if kind == 0:
            off += 2
        elif kind == 0xFFFF:
            off += 4
        else:
            text, off = read_sz(data, off)
        if off + 2 > len(data):
            break
        extra = struct.unpack_from("<H", data, off)[0]
        off += 2 + extra
        if off % 4:
            off += 4 - (off % 4)
        out["items"].append({"id": cid, "class": cls, "text": text, "rect": (x, y, cx, cy)})
    return out


def load(path: Path):
    pe = pefile.PE(str(path), fast_load=True)
    pe.parse_data_directories(
        directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_RESOURCE"]]
    )
    return pe


def useful(text: str) -> bool:
    text = text.strip()
    if not text or len(text) > 1000:
        return False
    if not any("A" <= ch <= "z" for ch in text):
        return False
    return True


def pair_dialogs(current, official):
    pairs = []
    for dialog_id in sorted(set(official) & set(current), key=lambda value: int(value)):
        cur = parse_dialog(current[dialog_id])
        off = parse_dialog(official[dialog_id])
        if useful(cur["title"]) and off["title"].strip() and cur["title"] != off["title"]:
            pairs.append((cur["title"], off["title"], {"kind": "dialog", "id": dialog_id}))
        # Pair controls structurally.  Control IDs change between versions, so
        # fall back to class + geometry, and finally to the ordinal within a
        # class only when both sides have the same number of labelled controls.
        official_items = off["items"]
        used: set[int] = set()
        for current_item in cur["items"]:
            source = current_item["text"]
            if not useful(source):
                continue
            candidates = [
                (index, item)
                for index, item in enumerate(official_items)
                if index not in used
                and item["class"] == current_item["class"]
                and useful(item["text"])
                and item["text"] != source
            ]
            match = None
            for index, item in candidates:
                if (
                    current_item["id"] != 0xFFFFFFFF
                    and item["id"] == current_item["id"]
                ):
                    match = index
                    break
            if match is None:
                current_rect = current_item["rect"]
                geometry = [
                    (abs(item["rect"][1] - current_rect[1]), index)
                    for index, item in candidates
                    if abs(item["rect"][2] - current_rect[2]) <= 2
                    and abs(item["rect"][1] - current_rect[1]) <= 8
                ]
                if geometry:
                    match = min(geometry)[1]
            if match is None:
                current_class = [item for item in cur["items"] if item["class"] == current_item["class"] and useful(item["text"])]
                official_class = [item for item in official_items if item["class"] == current_item["class"] and useful(item["text"])]
                if len(current_class) == len(official_class):
                    order = current_class.index(current_item)
                    match = official_items.index(official_class[order])
            if match is None:
                continue
            used.add(match)
            target = official_items[match]["text"]
            pairs.append(
                (
                    source,
                    target,
                    {
                        "kind": "dialog",
                        "id": dialog_id,
                        "control": str(current_item["id"]),
                        "class": current_item["class"],
                    },
                )
            )
    return pairs


def pair_menus(current, official):
    pairs = []
    for menu_id in sorted(set(official) & set(current), key=lambda value: int(value)):
        cur = parse_menu(current[menu_id])
        off = parse_menu(official[menu_id])
        for index in range(min(len(cur), len(off))):
            source = cur[index][1]
            target = off[index][1]
            if useful(source) and target.strip() and source != target:
                pairs.append(
                    (source, target, {"kind": "menu", "id": menu_id, "index": index})
                )
    return pairs


def pair_strings(current, official):
    pairs = []
    for block in sorted(set(official) & set(current), key=lambda value: int(value)):
        cur = parse_string_table(current[block])
        off = parse_string_table(official[block])
        for index in range(min(len(cur), len(off))):
            source = cur[index]
            target = off[index]
            if useful(source) and target.strip() and source != target:
                pairs.append(
                    (source, target, {"kind": "string", "id": block, "index": index})
                )
    return pairs


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--official-vmui", required=True, type=Path)
    parser.add_argument("--official-vmappsdk", required=True, type=Path)
    parser.add_argument("--current-exe", required=True, type=Path)
    parser.add_argument("--current-vmapputil", required=True, type=Path)
    parser.add_argument("--out", type=Path, default=Path("build/official-import"))
    args = parser.parse_args()
    if pefile is None:
        print("pefile is required: pip install pefile", file=sys.stderr)
        return 2

    sources = [
        ("vmware.exe", args.current_exe, args.official_vmui),
        ("vmapputil.dll", args.current_vmapputil, args.official_vmappsdk),
    ]
    pairs = []
    for module, current_path, official_path in sources:
        current_pe = load(current_path)
        official_pe = load(official_path)
        current = {type_id: dict(entries(current_pe, type_id)) for type_id in (RT_DIALOG, RT_MENU, RT_STRING)}
        official = {type_id: dict(entries(official_pe, type_id)) for type_id in (RT_DIALOG, RT_MENU, RT_STRING)}
        local = []
        local += pair_dialogs(current[RT_DIALOG], official[RT_DIALOG])
        local += pair_menus(current[RT_MENU], official[RT_MENU])
        local += pair_strings(current[RT_STRING], official[RT_STRING])
        for source, target, context in local:
            pairs.append((module, source, target, context))

    by_source = {}
    conflicts = []
    for module, source, target, context in pairs:
        key = (module, source)
        existing = by_source.get(key)
        if existing and existing["target"] != target:
            conflicts.append({"module": module, "source": source, "targets": [existing["target"], target]})
            continue
        if existing:
            continue
        by_source[key] = {
            "key": f"ui.{module}.{hashlib.sha256(source.encode('utf-8')).hexdigest()[:16]}",
            "source": source,
            "target": target,
            "module": module,
            "status": "imported-official",
            "channel": "ui",
            "note": "official VMware Workstation 17.6.4 zh_CN UI resource",
            "sourceHash": hashlib.sha256(source.encode("utf-8")).hexdigest()[:16],
            "context": context,
            "provenance": "official-17.6.4-vmui" if module == "vmware.exe" else "official-17.6.4-vmappsdk",
        }

    args.out.mkdir(parents=True, exist_ok=True)
    records = sorted(by_source.values(), key=lambda item: item["key"])
    (args.out / "ui-official.jsonl").write_text(
        "\n".join(json.dumps(record, ensure_ascii=False) for record in records) + "\n",
        encoding="utf-8",
    )
    report = {
        "pairs": len(pairs),
        "unique": len(records),
        "conflicts": len(conflicts),
        # The first pair wins; list the discarded alternatives so a reviewer can
        # check that the chosen target is the right one.
        "conflictSamples": conflicts[:50],
        "modules": {
            module: sum(1 for record in records if record["module"] == module)
            for module, _, _ in sources
        },
    }
    (args.out / "ui-report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(json.dumps(report, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())