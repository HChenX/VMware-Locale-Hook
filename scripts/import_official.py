#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Import official VMware 17.6.4 zh_CN translations into a VMLH language pack.

The official catalog is key based.  Every key is matched against the current
English reference and the translation is kept only when its printf argument
semantics still match.  Anything else is written to the manual queue.  This
script never performs machine translation.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
from pathlib import Path

LINE = re.compile(r'^([^\s=]+)\s*=\s*"(.*)"\s*$')
SPEC = re.compile(
    r"%(?:(\d+)\$)?[-+#0' ]*(?:\d+|\*)?(?:\.(?:\d+|\*))?"
    r"(I64|I32|ll|hh|h|l|L|q|j|z|t|w)?([diouxXeEfFgGaAcCsSpn])"
)


def decode_vmsg(value: str) -> str:
    data = value.encode("utf-8")
    out = bytearray()
    index = 0
    while index < len(data):
        if data[index] == 0x7C and index + 2 < len(data):
            try:
                out.append(int(data[index + 1:index + 3], 16))
                index += 3
                continue
            except ValueError:
                pass
        out.append(data[index])
        index += 1
    return out.decode("utf-8", "replace")


def parse_official(path: Path) -> dict[str, str]:
    catalog: dict[str, str] = {}
    text = path.read_text(encoding="utf-8-sig", errors="replace")
    for line in text.splitlines():
        match = LINE.match(line)
        if not match:
            continue
        key = match.group(1)
        if key.startswith("."):
            continue
        catalog[key] = decode_vmsg(match.group(2))
    return catalog


def parse_args(text: str) -> dict[int, str]:
    result: dict[int, str] = {}
    next_index = 1
    for match in SPEC.finditer(text.replace("%%", "")):
        index = int(match.group(1)) if match.group(1) else next_index
        if not match.group(1):
            next_index += 1
        result[index] = (match.group(2) or "") + match.group(3)
    return result


def source_hash(source: str) -> str:
    return hashlib.sha256(source.encode("utf-8")).hexdigest()[:16]


def read_jsonl(path: Path) -> dict[str, dict]:
    result: dict[str, dict] = {}
    if not path.is_file():
        return result
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line:
            entry = json.loads(line)
            result[entry["key"]] = entry
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--official", required=True, type=Path)
    parser.add_argument("--reference", required=True, type=Path)
    parser.add_argument("--pack", required=True, type=Path)
    parser.add_argument("--out", type=Path, default=Path("build/official-import"))
    args = parser.parse_args()

    reference = json.loads(args.reference.read_text(encoding="utf-8"))["keys"]
    official = parse_official(args.official)
    overrides = {}
    for line in (args.pack / "official-overrides.jsonl").read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            entry = json.loads(line)
            overrides[entry["key"]] = entry
    manual = read_jsonl(args.pack / "strings" / "catalog-manual.jsonl")

    official_out: list[dict] = []
    queue: list[dict] = []
    stats = {"official": 0, "override": 0, "manual": 0, "missing": 0, "formatMismatch": 0}

    for key in sorted(reference):
        ref = reference[key]
        source = ref.get("source", "")
        module = sorted(ref.get("modules", []))[0] if ref.get("modules") else ""
        if not source.strip():
            continue
        if key in manual:
            stats["manual"] += 1
            continue
        override = overrides.get(key)
        if override is not None:
            official_out.append(
                {
                    "key": key,
                    "source": source,
                    "target": decode_vmsg(override["target"]),
                    "module": module,
                    "status": "reviewed",
                    "channel": "catalog",
                    "note": "official 17.6.4 zh_CN with correction: " + override.get("reason", ""),
                    "sourceHash": source_hash(source),
                }
            )
            stats["override"] += 1
            continue
        target = official.get(key)
        if target is None:
            stats["missing"] += 1
            queue.append({"key": key, "source": source, "module": module, "reason": "not in official catalog"})
            continue
        if parse_args(source) != parse_args(target):
            stats["formatMismatch"] += 1
            queue.append(
                {
                    "key": key,
                    "source": source,
                    "module": module,
                    "reason": "official format arguments differ",
                    "official": target,
                }
            )
            continue
        official_out.append(
            {
                "key": key,
                "source": source,
                "target": target,
                "module": module,
                "status": "imported-official",
                "channel": "catalog",
                "note": "official VMware Workstation 17.6.4 zh_CN",
                "sourceHash": source_hash(source),
            }
        )
        stats["official"] += 1

    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "catalog-official.jsonl").write_text(
        "\n".join(json.dumps(entry, ensure_ascii=False) for entry in official_out) + "\n",
        encoding="utf-8",
    )
    (args.out / "manual-queue.json").write_text(
        json.dumps({"schema": 1, "items": queue}, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    report = {
        "schema": 1,
        "official": str(args.official),
        "referenceKeys": len(reference),
        "officialKeys": len(official),
        "stats": stats,
        "officialEntries": len(official_out),
        "manualEntries": len(manual),
        "queueEntries": len(queue),
    }
    (args.out / "report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(json.dumps(report["stats"], ensure_ascii=False))
    print(f"wrote {args.out / 'catalog-official.jsonl'}")
    print(f"manual queue: {len(queue)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())