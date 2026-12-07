#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Build the runtime source-text -> translation map.

The runtime bridge is keyed by the English source string.  This script refuses
to silently pick one of several conflicting translations: conflicts must be
resolved explicitly in text-map-overrides.json.
"""
from __future__ import annotations

import argparse
import json
from collections import defaultdict
from pathlib import Path


def normalize_source(source: str) -> list[str]:
    variants = [source]
    if source.strip() != source:
        variants.append(source.strip())
    if source.endswith("..."):
        variants.append(source[:-3] + "…")
    if "&" in source:
        stripped = []
        index = 0
        while index < len(source):
            if source[index] == "&" and index + 1 < len(source) and source[index + 1] != "&":
                index += 1
                continue
            stripped.append(source[index])
            index += 1
        variants.append("".join(stripped))
    return variants


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--pack", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--overrides", type=Path)
    args = parser.parse_args()

    entries = {}
    for path in sorted((args.pack / "strings").glob("*.jsonl")):
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            entry = json.loads(line)
            entries[entry["key"]] = entry

    overrides = {}
    if args.overrides and args.overrides.is_file():
        overrides = json.loads(args.overrides.read_text(encoding="utf-8"))

    by_source: dict[str, set[str]] = defaultdict(set)
    for entry in entries.values():
        if entry.get("status") in ("todo", "rejected"):
            continue
        target = entry.get("target", "")
        source = entry.get("source", "")
        if not target.strip() or not source.strip():
            continue
        by_source[source].add(target)

    conflicts = {source: sorted(targets) for source, targets in by_source.items() if len(targets) > 1}
    unresolved = {source: targets for source, targets in conflicts.items() if source not in overrides}
    if unresolved:
        print(f"unresolved source conflicts: {len(unresolved)}")
        for source, targets in list(unresolved.items())[:30]:
            print(" ", repr(source), "=>", targets)
        return 2

    mapping = {}
    for source, targets in by_source.items():
        mapping[source] = overrides.get(source, sorted(targets)[0])
    for source, target in overrides.items():
        mapping[source] = target

    # Add safe variants without ever overriding an existing explicit source.
    for source, target in list(mapping.items()):
        for variant in normalize_source(source):
            if variant not in mapping:
                mapping[variant] = target

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(mapping, ensure_ascii=False, indent=0), encoding="utf-8")
    report = {
        "entries": len(entries),
        "sources": len(mapping),
        "conflicts": len(conflicts),
        "overrides": len(overrides),
    }
    (args.out.parent / "text-map.report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(json.dumps(report, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
