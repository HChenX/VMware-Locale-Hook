#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Derive a zh_TW *draft* pack from the zh_CN translations.

This is a scripted conversion, not machine translation.  Converted entries
are marked converted-official and must not be presented as reviewed.
Existing entries whose status is reviewed are preserved verbatim; a reviewed
entry whose English source no longer matches zh_CN aborts the run so it can be
re-reviewed instead of being silently overwritten.
"""
from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Terminology that OpenCC does not cover.  Keys are written in simplified
# Chinese and converted with the same converter before they are applied to the
# converted text, so a simplified key never silently fails to match.
TERMS = {
    "虚拟机": "虛擬機器",
    "客户机": "客體",
    "主机": "主機",
    "数据存储": "資料存放區",
    "数据中心": "資料中心",
    "清单": "詳細目錄",
    "首选项": "偏好設定",
    "默认": "預設",
    "网络": "網路",
    "视频": "視訊",
    "信息": "資訊",
    "支持": "支援",
    "创建": "建立",
    "设置": "設定",
    "硬件": "硬體",
    "软件": "軟體",
    "驱动器": "磁碟機",
    "内存": "記憶體",
    "设备": "裝置",
    "文件夹": "資料夾",
    "连接": "連線",
    "断开": "中斷連線",
    "共享": "共用",
    "复制": "複製",
    "粘贴": "貼上",
    "剪切": "剪下",
    "自定义": "自訂",
    "高级": "進階",
    "帮助": "說明",
    "关于": "關於",
    "浏览": "瀏覽",
    "保存": "儲存",
    "搜索": "搜尋",
    "查看": "檢視",
    "标签": "標籤",
    "用户": "使用者",
    "屏幕": "螢幕",
    "光盘": "光碟",
    "鼠标": "滑鼠",
    "打印": "列印",
    "文件": "檔案",
    "打开": "開啟",
    "关闭": "關閉",
    "启用": "啟用",
    "禁用": "停用",
}


def converted_terms(converter) -> list[tuple[str, str]]:
    """Term pairs whose keys match the already converted text."""
    pairs: list[tuple[str, str]] = []
    for source, target in TERMS.items():
        converted = converter.convert(source)
        if converted != target:
            pairs.append((converted, target))
    # Longest key first so "数据存储" wins over a shorter overlapping term.
    pairs.sort(key=lambda pair: len(pair[0]), reverse=True)
    return pairs


def load_preserved(target_dir: Path) -> dict[str, dict]:
    preserved: dict[str, dict] = {}
    if target_dir.exists():
        for path in sorted(target_dir.glob("*.jsonl")):
            for line in path.read_text(encoding="utf-8").splitlines():
                line = line.strip()
                if not line:
                    continue
                entry = json.loads(line)
                if entry.get("status") == "reviewed":
                    preserved[entry["key"]] = entry
    return preserved


def render_pack(
    source_dir: Path,
    preserved: dict[str, dict],
    converter,
    terms: list[tuple[str, str]],
) -> tuple[dict[str, str], int, int]:
    """Render all target files in memory; never touches target_dir."""
    rendered: dict[str, str] = {}
    count = 0
    preserved_count = 0
    seen_preserved: set[str] = set()
    for path in sorted(source_dir.glob("*.jsonl")):
        records = []
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            entry = json.loads(line)
            key = entry["key"]
            if key in preserved:
                manual = preserved[key]
                if manual.get("source") != entry.get("source"):
                    raise SystemExit(
                        f"reviewed entry {key} has a different English source than zh_CN; "
                        "review it before regenerating zh_TW"
                    )
                records.append(manual)
                seen_preserved.add(key)
                preserved_count += 1
                continue
            target = entry.get("target", "")
            if target:
                target = converter.convert(target)
                for source, replacement in terms:
                    target = target.replace(source, replacement)
                target = target.replace("虛擬機器器", "虛擬機器")
            entry["target"] = target
            entry["status"] = "converted-official"
            entry["note"] = "derived from official 17.6.4 zh_CN with OpenCC s2twp; not independently reviewed"
            records.append(entry)
        rendered[path.name] = (
            "\n".join(json.dumps(record, ensure_ascii=False) for record in records) + "\n"
        )
        count += len(records)
    missing = sorted(set(preserved) - seen_preserved)
    if missing:
        preview = ", ".join(missing[:10])
        extra = f" (+{len(missing) - 10} more)" if len(missing) > 10 else ""
        raise SystemExit(
            f"reviewed zh_TW entries are missing from zh_CN: {preview}{extra}; "
            "review whether to remove or rename these translations before regenerating zh_TW"
        )
    return rendered, count, preserved_count


def write_pack(target_dir: Path, rendered: dict[str, str]) -> None:
    target_dir.mkdir(parents=True, exist_ok=True)
    for old in target_dir.glob("*.jsonl"):
        old.unlink()
    for name, text in rendered.items():
        (target_dir / name).write_text(text, encoding="utf-8")


def main() -> int:
    import opencc

    converter = opencc.OpenCC("s2twp")
    terms = converted_terms(converter)
    source_dir = ROOT / "packs" / "zh_CN" / "strings"
    target_dir = ROOT / "packs" / "zh_TW" / "strings"
    preserved = load_preserved(target_dir)
    # render_pack validates every reviewed source before target_dir is touched.
    rendered, count, preserved_count = render_pack(
        source_dir, preserved, converter, terms
    )
    write_pack(target_dir, rendered)
    print(
        f"converted {count} entries ({preserved_count} reviewed preserved) -> {target_dir}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
