#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Audit a language pack for consistency, terminology and formatting defects."""
from __future__ import annotations

import argparse
import json
import re
from collections import Counter, defaultdict
from pathlib import Path

SPEC_RE = re.compile(
    r"%(?:(\d+)\$)?[-+#0' ]*(?:\d+|\*)?(?:\.(?:\d+|\*))?"
    r"(I64|I32|ll|hh|h|l|L|q|j|z|t|w)?([diouxXeEfFgGaAcCsSpn])"
)

BRANDS = [
    "VMware Workstation",
    "VMware Fusion",
    "VMware ESXi",
    "VMware vSphere",
    "VMware vCenter",
    "VMware Tools",
    "Broadcom",
    "CEIP",
    "TPM",
]

TERMS = {
    "zh_CN": [
        ("guest", ["客户操作系统", "来宾操作系统"], "客户机操作系统"),
        ("host", ["宿主"], "主机"),
        ("virtual machine", ["虚拟机器", "虚拟计算机"], "虚拟机"),
        ("snapshot", [], "快照"),
        ("datastore", ["数据仓库", "数据存放"], "数据存储"),
        ("preferences", ["偏好设置", "首选项设置"], "首选项"),
    ],
    "zh_TW": [
        ("guest", ["客戶作業系統", "來賓作業系統"], "客體作業系統"),
        ("host", ["宿主"], "主機"),
        ("virtual machine", [r"虛擬機(?!器)"], "虛擬機器"),
        ("preferences", ["首選項"], "偏好設定"),
    ],
}

PROPER_NOUN = re.compile(
    r"^(VMware|macOS|OS X|Linux|Windows|FreeBSD|Solaris|NetWare|ESXi|vSphere|vCenter|"
    r"Workstation|Fusion|Player|Intel|AMD|Arm|USB|PCI|SCSI|SATA|NVMe|IDE|BIOS|UEFI|"
    r"TPM|CEIP|Broadcom|VMware Tools|.*[0-9].*)$",
    re.IGNORECASE,
)


TECHNICAL_PREFIX = re.compile(
    r"^(CD/DVD|VMnet|VMCI|VMware|Ctrl\+|Esc$|N&?VMe|&?Linux$|\d+x\d+|VMware Tools|macOS|Windows|Linux|LSI Logic|BusLogic|BIOS|SCSI|SATA|NVMe)",
    re.IGNORECASE,
)


def is_technical(text: str) -> bool:
    text = text.lstrip("&")
    if TECHNICAL_PREFIX.match(text):
        return True
    if "%%" in text:
        return True
    if len(text) <= 24 and " " not in text:
        return True
    return text in ("...", "®", "+", "-", "<>", ".", "&", "%")


def parse_args_map(text: str):
    result = {}
    next_index = 1
    for match in SPEC_RE.finditer(text.replace("%%", "")):
        index = int(match.group(1)) if match.group(1) else next_index
        if not match.group(1):
            next_index += 1
        result[index] = (match.group(2) or "") + match.group(3)
    return result


def load_entries(pack: Path):
    entries = {}
    for path in sorted((pack / "strings").glob("*.jsonl")):
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if line:
                entry = json.loads(line)
                entries[entry["key"]] = entry
    return entries


def load_exceptions(pack: Path):
    path = pack / "audit-exceptions.json"
    if not path.is_file():
        return {}
    data = json.loads(path.read_text(encoding="utf-8"))
    result = {}
    for item in data.get("exceptions", []):
        result[(item.get("key", ""), item.get("rule", ""))] = item.get("reason", "")
    return result


def add(issues, severity, rule, key, module, source, target, message):
    issues.append(
        {
            "severity": severity,
            "rule": rule,
            "key": key,
            "module": module,
            "source": source,
            "target": target,
            "message": message,
        }
    )


def load_glossary(pack: Path):
    path = pack / "glossary.json"
    if not path.is_file():
        return []
    return json.loads(path.read_text(encoding="utf-8")).get("terms", [])


def audit(pack: Path, locale: str, reference, text_map):
    entries = load_entries(pack)
    exceptions = load_exceptions(pack)
    glossary = load_glossary(pack)
    issues = []
    by_source = defaultdict(set)

    for key, entry in entries.items():
        source = entry.get("source", "")
        target = entry.get("target", "")
        module = entry.get("module", "")
        status = entry.get("status", "")
        if not target.strip():
            if status not in ("todo", "rejected"):
                add(issues, "error", "empty-target", key, module, source, target, "empty translation")
            continue
        by_source[source].add(target)

        source_args = parse_args_map(source)
        target_args = parse_args_map(target)
        if "%n" in target:
            add(issues, "error", "percent-n", key, module, source, target, "translation contains %n")
        if source_args != target_args:
            add(
                issues,
                "error",
                "arguments",
                key,
                module,
                source,
                target,
                f"format arguments differ: {source_args} vs {target_args}",
            )

        if re.search(r"[\u3040-\u30ff]", target):
            add(issues, "error", "japanese", key, module, source, target, "target contains kana")
        if "\ufffd" in target or re.search(r"[\ue000-\uf8ff]", target):
            add(issues, "error", "bad-codepoint", key, module, source, target, "target contains replacement/private-use chars")

        for brand in BRANDS:
            if brand not in source:
                continue
            if brand == "VMware Workstation" and "工作站" in target:
                add(issues, "error", "brand", key, module, source, target, "VMware Workstation translated as 工作站")
            if brand == "VMware Tools" and "VMware 工具" in target:
                add(issues, "error", "brand", key, module, source, target, "VMware Tools translated")
        if "Workstation" in source and "工作站" in target:
            add(issues, "error", "brand", key, module, source, target, "Workstation translated as 工作站")

        for term, bad_variants, preferred in TERMS.get(locale, []):
            if term.lower() not in source.lower():
                continue
            for bad in bad_variants:
                if re.search(bad, target):
                    add(
                        issues,
                        "error",
                        "term",
                        key,
                        module,
                        source,
                        target,
                        f"terminology: expected {preferred}, found {bad}",
                    )

        technical = is_technical(source.strip())
        for term in glossary:
            needle = term.get("source", "")
            expected = term.get("target", "")
            if not needle or not expected:
                continue
            if re.search(r"\b" + re.escape(needle) + r"\b", source, re.IGNORECASE):
                if expected not in target and (key, "glossary") not in exceptions:
                    add(
                        issues,
                        "warning",
                        "glossary",
                        key,
                        module,
                        source,
                        target,
                        f"glossary term {needle!r} should map to {expected!r}",
                    )

        if not re.search(r"[\u3400-\u9fff]", target) and re.search(r"[A-Za-z]{3,}", source):
            if (
                (key, "untranslated") not in exceptions
                and not technical
                and not PROPER_NOUN.match(source.strip())
                and not source.strip().isupper()
            ):
                add(issues, "warning", "untranslated", key, module, source, target, "target has no CJK")

        if (
            target == source
            and source.strip()
            and (key, "identity") not in exceptions
            and not technical
            and not PROPER_NOUN.match(source.strip())
            and not source.strip().isupper()
        ):
            add(issues, "warning", "identity", key, module, source, target, "target equals source")

        if len(source) > 8 and len(target) > 2:
            ratio = len(target) / len(source)
            if ratio > 2.2:
                add(issues, "warning", "length", key, module, source, target, f"length ratio {ratio:.2f}")

    for source, targets in by_source.items():
        if len(targets) <= 1:
            continue
        # A context-specific exception for one key suppresses the source-level
        # warning for all keys sharing that source (for example 移除 vs 删除).
        if any(
            (key, "same-source") in exceptions
            for key, entry in entries.items()
            if entry.get("source") == source
        ):
            continue
        for key, entry in entries.items():
            if entry.get("source") != source:
                continue
            add(
                issues,
                "error",
                "same-source",
                key,
                entry.get("module", ""),
                source,
                entry.get("target", ""),
                f"source rendered with {len(targets)} different targets",
            )

    if text_map and text_map.is_file():
        mapping = json.loads(text_map.read_text(encoding="utf-8"))
        for entry in entries.values():
            source = entry.get("source", "")
            target = entry.get("target", "")
            mapped = mapping.get(source)
            if mapped and target and mapped != target and (entry["key"], "text-map") not in exceptions:
                add(
                    issues,
                    "error",
                    "text-map",
                    entry["key"],
                    entry.get("module", ""),
                    source,
                    target,
                    f"text-map has a different target: {mapped}",
                )

    if reference and reference.is_file():
        reference_keys = json.loads(reference.read_text(encoding="utf-8")).get("keys", {})
        for key, entry in entries.items():
            ref = reference_keys.get(key)
            if ref and entry.get("source") and ref.get("source") != entry["source"]:
                add(
                    issues,
                    "warning",
                    "source-drift",
                    key,
                    entry.get("module", ""),
                    entry["source"],
                    entry.get("target", ""),
                    "source differs from the installed product",
                )

    errors = [item for item in issues if item["severity"] == "error"]
    warnings = [item for item in issues if item["severity"] == "warning"]
    status = Counter(entry.get("status", "") for entry in entries.values())
    stats = {
        "entries": len(entries),
        "errors": len(errors),
        "warnings": len(warnings),
        "status": dict(status),
        "byRule": dict(Counter(item["rule"] for item in errors + warnings)),
        "reviewedPercent": round(100.0 * status.get("reviewed", 0) / max(1, len(entries)), 1),
    }
    return {"locale": locale, "stats": stats, "errors": errors, "warnings": warnings}


def markdown(report):
    lines = [f"# Translation audit: {report['locale']}", ""]
    stats = report["stats"]
    lines += [
        f"- entries: {stats['entries']}",
        f"- errors: {stats['errors']}",
        f"- warnings: {stats['warnings']}",
        f"- reviewed: {stats['reviewedPercent']}%",
        f"- status: {stats['status']}",
        "",
    ]
    for title, items in (("Errors", report["errors"]), ("Warnings", report["warnings"])):
        lines.append(f"## {title} ({len(items)})")
        lines.append("")
        for item in items[:200]:
            lines.append(
                f"- **{item['rule']}** key={item['key']} ({item['module']}): {item['message']}"
            )
            lines.append(f"  - source: {item['source']!r}")
            lines.append(f"  - target: {item['target']!r}")
        lines.append("")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--pack", required=True, type=Path)
    parser.add_argument("--locale", required=True)
    parser.add_argument("--reference", type=Path)
    parser.add_argument("--text-map", type=Path)
    parser.add_argument("--json-out", type=Path)
    parser.add_argument("--markdown-out", type=Path)
    parser.add_argument("--strict", action="store_true")
    args = parser.parse_args()

    report = audit(args.pack, args.locale, args.reference, args.text_map)
    text = markdown(report)
    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    if args.markdown_out:
        args.markdown_out.parent.mkdir(parents=True, exist_ok=True)
        args.markdown_out.write_text(text, encoding="utf-8")
    stats = report["stats"]
    print(
        f"{report['locale']}: entries={stats['entries']} errors={stats['errors']} "
        f"warnings={stats['warnings']} reviewed={stats['reviewedPercent']}%"
    )
    if report["stats"]["errors"]:
        return 2
    if args.strict and report["stats"]["warnings"]:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())