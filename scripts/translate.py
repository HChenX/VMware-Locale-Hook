#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Generate machine-translation seed packs for VMware message catalogs.

Input:  a reference.json produced by "vmlh extract".
Output: one or more JSONL files in the style consumed by vmlh packs.

The script:
  * protects printf specifiers, |HH escapes, tabs and accelerator markers,
  * batches strings through Google's public translate endpoint,
  * restores every protected token and verifies the argument map,
  * applies a locale-specific glossary/cleanup pass,
  * writes a cache so interrupted runs resume where they stopped.

Machine output is a seed; human review is expected. Network access is required.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

DELIMITER = "\n@@@\n"
FORMAT_RE = re.compile(
    r"%(?:\d+\$)?[-+#0' ]*(?:\d+|\*)?(?:\.(?:\d+|\*))?"
    r"(?:hh|h|ll|l|L|q|j|z|t|I64|I32|w)?[diouxXeEfFgGaAcCsSpn]"
)
ESCAPE_RE = re.compile(r"\|([0-9A-Fa-f]{2})")
CJK_LATIN_SPACE = re.compile(r"([\u3400-\u9fff])([A-Za-z0-9])")
LATIN_CJK_SPACE = re.compile(r"([A-Za-z0-9])([\u3400-\u9fff])")

# Exact source-text overrides. These are reviewed terminology choices that
# machine translation frequently gets wrong (for example "Library" -> 图书馆).
EXACT = {
    "zh_CN": {
        "Library": "库",
        "Preferences": "首选项",
        "Home": "主页",
        "Power On": "开启电源",
        "Power Off": "关闭电源",
        "Suspend": "挂起",
        "Restart": "重新启动",
        "Revert to Snapshot": "恢复到快照",
        "Snapshot Manager": "快照管理器",
        "Take Snapshot": "拍摄快照",
        "Virtual Machine Settings": "虚拟机设置",
        "Shared Folders": "共享文件夹",
        "Network Adapter": "网络适配器",
        "Removable Devices": "可移动设备",
        "Options": "选项",
        "Hardware": "硬件",
        "Processors": "处理器",
        "Memory": "内存",
        "Sound Card": "声卡",
        "Printer": "打印机",
        "USB Controller": "USB 控制器",
        "VMware Tools": "VMware Tools",
        "Clone of %s": "%s 的克隆",
        "Select a file": "选择文件",
        "Open": "打开",
        "Close": "关闭",
        "Cancel": "取消",
        "OK": "确定",
        "Apply": "应用",
        "Help": "帮助",
        "Yes": "是",
        "No": "否",
        "Finish": "完成",
        "Next >": "下一步 >",
        "< Back": "< 上一步",
        "Name": "名称",
        "State": "状态",
        "Target": "目标",
        "Status": "状态",
        "Start Time": "开始时间",
        "Initiated by": "发起者",
    },
    "zh_TW": {
        "Library": "資源庫",
        "Preferences": "偏好設定",
        "Home": "首頁",
        "Power On": "開啟電源",
        "Power Off": "關閉電源",
        "Suspend": "暫停",
        "Restart": "重新啟動",
        "Revert to Snapshot": "還原至快照",
        "Snapshot Manager": "快照管理員",
        "Take Snapshot": "拍攝快照",
        "Virtual Machine Settings": "虛擬機器設定",
        "Shared Folders": "共用資料夾",
        "Network Adapter": "網路卡",
        "Removable Devices": "卸除式裝置",
        "Options": "選項",
        "Hardware": "硬體",
        "Processors": "處理器",
        "Memory": "記憶體",
        "Sound Card": "音效卡",
        "Printer": "印表機",
        "USB Controller": "USB 控制器",
        "VMware Tools": "VMware Tools",
        "Clone of %s": "%s 的複本",
        "Select a file": "選擇檔案",
        "Open": "開啟",
        "Close": "關閉",
        "Cancel": "取消",
        "OK": "確定",
        "Apply": "套用",
        "Help": "說明",
        "Yes": "是",
        "No": "否",
        "Finish": "完成",
        "Next >": "下一步 >",
        "< Back": "< 上一步",
        "Name": "名稱",
        "State": "狀態",
        "Target": "目標",
        "Status": "狀態",
        "Start Time": "開始時間",
        "Initiated by": "起始者",
    },
}

# Word-level cleanup applied after translation, in order.
REPLACEMENTS = {
    "zh_CN": [
        ("虚拟机器", "虚拟机"),
        ("虚拟计算机", "虚拟机"),
        ("图书馆", "库"),
        ("VMware 工具", "VMware Tools"),
        ("VMware工具", "VMware Tools"),
        ("开机", "开启电源"),
        ("适配器", "适配器"),
        ("硬盘驱动器", "硬盘"),
    ],
    "zh_TW": [
        ("虛擬機(?!器)", "虛擬機器"),
        ("圖書館", "資源庫"),
        ("首選項", "偏好設定"),
        ("VMware 工具", "VMware Tools"),
        ("VMware工具", "VMware Tools"),
        ("克隆", "複本"),
        ("共享", "共用"),
        ("資訊設備", "資訊設備"),
        ("適配器", "介面卡"),
        ("硬盤", "硬碟"),
        ("內存", "記憶體"),
        ("默認", "預設"),
        ("保存", "儲存"),
        ("文件夾", "資料夾"),
        ("搜索", "搜尋"),
        ("查找", "尋找"),
        ("支持", "支援"),
        ("軟件", "軟體"),
        ("網絡", "網路"),
        ("視頻", "影片"),
        ("鼠標", "滑鼠"),
        ("進程", "處理程序"),
        ("打印機", "印表機"),
        ("設置", "設定"),
        ("卸載", "解除安裝"),
        ("加載", "載入"),
        ("鏈接", "連結"),
        ("服務器", "伺服器"),
        ("恢復", "還原"),
        ("全屏", "全螢幕"),
        ("屏幕", "螢幕"),
        ("文件", "檔案"),
        ("目錄", "目錄"),
    ],
}

UI_MODULES = {
    "vmware.exe", "vmwarecui.dll", "vmwarewui.dll", "vmwarebase.dll",
    "vmappcfg.dll", "vmware-kvm.exe", "vmware-tray-helper.dll",
    "vmnetcfg.exe", "vmware-remotemks.exe", "vmclientcore.dll",
}
TOOL_MODULES = {
    "vmcli.exe", "vix.dll", "vmrun.exe", "vmware-vdiskmanager.exe",
    "dictTool.exe", "vmappsdk.dll", "vmwarestring.dll",
}
ACCELERATOR_KEYS = re.compile(r"(^msg\.(vmui|wui|cui)\.menu\.|^button\.|^menu\.|^msg\.(vmui|wui)\.toolbar\.)")


def bucket_for(modules: list[str]) -> str:
    primary = ""
    for module in modules:
        if module in UI_MODULES:
            return "ui"
        if module in TOOL_MODULES:
            primary = "tools"
        elif primary != "tools":
            primary = "other"
    return primary or "other"


def mask(source: str, key: str = "") -> tuple[str, list[str], tuple[str, str] | None]:
    tokens: list[str] = []

    def token(value: str) -> str:
        tokens.append(value)
        return f"__V{len(tokens) - 1}__"

    text = ESCAPE_RE.sub(lambda m: token("|" + m.group(1)), source)
    for control in ("\t", "\n", "\r"):
        if control in text:
            text = text.replace(control, token(control))
    text = text.replace("%%", token("%%"))
    text = FORMAT_RE.sub(lambda m: token(m.group(0)), text)
    accelerator = None
    match = re.search(r"&([A-Za-z0-9])", source)
    if match:
        accelerator = ("&", match.group(1).upper())
        text = text.replace(" & ", " and ").replace("&", "")
    else:
        # VMware sometimes uses "_X" as the mnemonic marker (for example
        # "Remove _Folder and Contents"). Only strip it for command/button
        # strings, where it cannot be part of a file name or identifier.
        if ACCELERATOR_KEYS.search(key) or source.startswith("_"):
            match = re.search(r"_([A-Za-z0-9])", source)
            if match:
                accelerator = ("_", match.group(1).upper())
                text = re.sub(r"_([A-Za-z0-9])", r"\1", text, count=1)
    return text, tokens, accelerator


def unmask(text: str, tokens: list[str]) -> str | None:
    for index, value in enumerate(tokens):
        placeholder = f"__V{index}__"
        if placeholder not in text:
            return None
        text = text.replace(placeholder, value)
    return text


def polish(text: str, locale: str) -> str:
    for pattern, replacement in REPLACEMENTS[locale]:
        text = re.sub(pattern, replacement, text)
    text = CJK_LATIN_SPACE.sub(r"\1 \2", text)
    text = LATIN_CJK_SPACE.sub(r"\1 \2", text)
    text = re.sub(r"[ \t]{2,}", " ", text)
    return text.strip()


def add_accelerator(text: str, accelerator: tuple[str, str] | None) -> str:
    if not accelerator:
        return text
    marker, letter = accelerator
    if f"({marker}{letter})" in text:
        return text
    match = re.search(r"(\.\.\.|…|\t|\|09)", text)
    suffix = f"({marker}{letter})"
    if match:
        return text[: match.start()] + suffix + text[match.start():]
    return text + suffix


def translate_batch(texts: list[str], locale: str, retries: int = 5) -> list[str]:
    joined = DELIMITER.join(texts)
    query = urllib.parse.quote(joined)
    url = (
        "https://translate.googleapis.com/translate_a/single"
        f"?client=gtx&sl=en&tl={locale}&dt=t&q={query}"
    )
    delay = 0.6
    for attempt in range(retries):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
            with urllib.request.urlopen(request, timeout=40) as response:
                payload = json.loads(response.read().decode("utf-8"))
            translated = "".join(segment[0] for segment in payload[0] if segment and segment[0])
            parts = translated.split(DELIMITER)
            if len(parts) == len(texts):
                return parts
            return [translate_single(text, locale) for text in texts]
        except Exception:
            if attempt == retries - 1:
                raise
            time.sleep(delay)
            delay *= 2
    raise RuntimeError("unreachable")


def translate_single(text: str, locale: str) -> str:
    url = (
        "https://translate.googleapis.com/translate_a/single"
        f"?client=gtx&sl=en&tl={locale}&dt=t&q={urllib.parse.quote(text)}"
    )
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request, timeout=40) as response:
        payload = json.loads(response.read().decode("utf-8"))
    return "".join(segment[0] for segment in payload[0] if segment and segment[0])


def load_json(path: Path) -> dict:
    if path.is_file():
        return json.loads(path.read_text(encoding="utf-8"))
    return {}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--reference", required=True, type=Path)
    parser.add_argument("--locale", required=True, choices=["zh_CN", "zh_TW"])
    parser.add_argument("--out", required=True, type=Path, help="packs/<locale>/strings")
    parser.add_argument("--cache", required=True, type=Path)
    parser.add_argument("--batch", type=int, default=12)
    parser.add_argument("--limit", type=int, default=0, help="debug: only translate N keys")
    parser.add_argument("--sleep", type=float, default=0.25)
    args = parser.parse_args()

    reference = json.loads(args.reference.read_text(encoding="utf-8"))
    keys: dict[str, dict] = reference["keys"]
    cache = load_json(args.cache)
    cache.setdefault(args.locale, {})
    locale_cache: dict[str, str] = cache[args.locale]

    pending: list[tuple[str, str, str]] = []
    seen_sources: set[str] = set()
    for key in sorted(keys):
        entry = keys[key]
        source = entry["source"]
        if not source.strip() or key.startswith("msg.literal"):
            continue
        if source in EXACT[args.locale] or source in locale_cache or source in seen_sources:
            continue
        if not re.search(r"[A-Za-z]", source):
            continue
        seen_sources.add(source)
        pending.append((key, source, entry["modules"][0] if entry.get("modules") else ""))
    if args.limit:
        pending = pending[: args.limit]

    print(f"keys={len(keys)} pending={len(pending)}", flush=True)
    processed = 0
    for offset in range(0, len(pending), args.batch):
        chunk = pending[offset: offset + args.batch]
        masked: list[str] = []
        contexts: list[tuple[str, str, list[str], tuple[str, str] | None, str]] = []
        for key, source, module in chunk:
            text, tokens, accelerator = mask(source, key)
            masked.append(text)
            contexts.append((key, source, tokens, accelerator, module))
        try:
            outputs = translate_batch(masked, args.locale)
        except Exception as error:
            print(f"batch failed: {error!r}", file=sys.stderr, flush=True)
            outputs = []
            for text in masked:
                try:
                    outputs.append(translate_single(text, args.locale))
                    time.sleep(args.sleep)
                except Exception:
                    outputs.append("")
        for (key, source, tokens, accelerator, module), output in zip(contexts, outputs):
            restored = unmask(output, tokens)
            if restored is None:
                restored = source
            restored = polish(restored, args.locale)
            restored = add_accelerator(restored, accelerator)
            locale_cache[source] = restored
            processed += 1
        if processed % 120 == 0 or processed == len(pending):
            args.cache.parent.mkdir(parents=True, exist_ok=True)
            args.cache.write_text(json.dumps(cache, ensure_ascii=False), encoding="utf-8")
            print(f"translated {processed}/{len(pending)}", flush=True)
        time.sleep(args.sleep)

    args.cache.parent.mkdir(parents=True, exist_ok=True)
    args.cache.write_text(json.dumps(cache, ensure_ascii=False), encoding="utf-8")

    # Build final entries; exact glossary overrides win.
    buckets: dict[str, list[dict]] = {}
    for key in sorted(keys):
        entry = keys[key]
        source = entry["source"]
        module = entry["modules"][0] if entry.get("modules") else ""
        if source in EXACT[args.locale]:
            target = EXACT[args.locale][source]
        else:
            target = locale_cache.get(source, "")
            if not target:
                target = polish(source, args.locale)
        if not target:
            continue
        record = {
            "key": key,
            "source": source,
            "target": target,
            "module": module,
            "status": "machine",
            "note": "machine translation; review recommended",
            "sourceHash": hashlib.sha256(source.encode("utf-8")).hexdigest()[:16],
        }
        buckets.setdefault(bucket_for(entry.get("modules", [])), []).append(record)

    args.out.mkdir(parents=True, exist_ok=True)
    for name, records in buckets.items():
        path = args.out / f"{name}.jsonl"
        with path.open("w", encoding="utf-8", newline="\n") as handle:
            for record in records:
                handle.write(json.dumps(record, ensure_ascii=False) + "\n")
        print(f"wrote {path} ({len(records)} entries)", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
