#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Build the legacy-UI text map used by the hook's runtime text bridge.

Sources:
  * English reference + translated catalog: source -> target
  * translated resource strings: Japanese source -> target
  * a small table of legacy UI labels that are compiled into vmappsdk
"""
from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

JA_OVERRIDES = {
    "zh_CN": {
        "参照(&R)...": "浏览(&R)...",
        "参照(&R)…": "浏览(&R)...",
        "参照(&B)...": "浏览(&B)...",
        "参照(&B)…": "浏览(&B)...",
        "標準(&T) (推奨)": "标准",
        "標準(&T)": "标准",
        "カスタム(&U)": "自定义",
        "カスタム(&C) (上級)": "自定义",
        "カスタム(&C)": "自定义",
        "インストーラ ディスク(&D)：": "安装光盘",
        "インストーラ ディスク イメージ ファイル(&M) (iso)：": "安装光盘映像文件",
        "Referenced Network Files:": "引用的网络文件：",
    },
    "zh_TW": {
        "参照(&R)...": "瀏覽(&R)...",
        "参照(&R)…": "瀏覽(&R)...",
        "参照(&B)...": "瀏覽(&B)...",
        "参照(&B)…": "瀏覽(&B)...",
        "標準(&T) (推奨)": "標準",
        "標準(&T)": "標準",
        "カスタム(&U)": "自訂",
        "カスタム(&C) (上級)": "自訂",
        "カスタム(&C)": "自訂",
        "インストーラ ディスク(&D)：": "安裝光碟",
        "インストーラ ディスク イメージ ファイル(&M) (iso)：": "安裝光碟映像檔案",
        "Referenced Network Files:": "參照的網路檔案：",
    },
}

TERMS = {
    "zh_CN": [("来宾", "客户机"), ("安装盘", "安装光盘")],
    "zh_TW": [("來賓", "客體"), ("訪客", "客體"), ("安裝盤", "安裝光碟")],
}


def fix_target(source: str, target: str, locale: str) -> str:
    if source in JA_OVERRIDES[locale]:
        return JA_OVERRIDES[locale][source]
    for old, new in TERMS[locale]:
        target = target.replace(old, new)
    match = re.search(r"\(&([A-Za-z0-9])\)", source)
    if not match:
        return target
    letter = re.escape(match.group(1))
    patterns = [
        re.compile(r"\(&" + letter + r"\)", re.IGNORECASE),
        re.compile(r"（" + letter + r"）", re.IGNORECASE),
        re.compile(r"\(" + letter + r"\)", re.IGNORECASE),
    ]
    if sum(len(pattern.findall(target)) for pattern in patterns) < 2:
        return target
    for pattern in patterns:
        target = pattern.sub("", target)
    target = target.strip()
    suffix = f"(&{match.group(1)})"
    for index, char in enumerate(target):
        if char in "：:":
            return target[:index].rstrip() + suffix + target[index:]
    for marker in ("...", "…"):
        index = target.find(marker)
        if index >= 0:
            return target[:index].rstrip() + suffix + target[index:]
    return target + suffix


JAPANESE_MANUAL = {
    "zh_CN": {
        "キャンセル": "取消",
        "ヘルプ": "帮助",
        "OK": "确定",
        "適用": "应用",
        "閉じる": "关闭",
        "戻る": "上一步",
        "次へ": "下一步",
        "完了": "完成",
        "はい": "是",
        "いいえ": "否",
    },
    "zh_TW": {
        "キャンセル": "取消",
        "ヘルプ": "說明",
        "OK": "確定",
        "適用": "套用",
        "閉じる": "關閉",
        "戻る": "上一步",
        "次へ": "下一步",
        "完了": "完成",
        "はい": "是",
        "いいえ": "否",
    },
}

MANUAL = {
    "zh_CN": {
        "Workspace": "工作区",
        "Input": "输入",
        "Hot Keys": "热键",
        "Display": "显示",
        "USB": "USB",
        "Updates": "更新",
        "Feedback": "反馈",
        "Shared VMs": "共享虚拟机",
        "Memory": "内存",
        "Priority": "优先级",
        "Devices": "设备",
        "Virtual Network Editor": "虚拟网络编辑器",
        "Add Network...": "添加网络...",
        "Remove Network": "删除网络",
        "Rename Network...": "重命名网络...",
        "VMnet Information": "虚拟机网络信息",
        "Restore Defaults": "恢复默认值",
        "Import...": "导入...",
        "Export...": "导出...",
        "Automatic Settings...": "自动设置...",
        "NAT Settings...": "NAT 设置...",
        "DHCP Settings...": "DHCP 设置...",
        "Apply": "应用",
        "Workstation 25H2 or later": "Workstation 25H2 或更高版本",
    },
    "zh_TW": {
        "Workspace": "工作區",
        "Input": "輸入",
        "Hot Keys": "熱鍵",
        "Display": "顯示",
        "USB": "USB",
        "Updates": "更新",
        "Feedback": "意見反應",
        "Shared VMs": "共用虛擬機器",
        "Memory": "記憶體",
        "Priority": "優先順序",
        "Devices": "裝置",
        "Virtual Network Editor": "虛擬網路編輯器",
        "Add Network...": "新增網路...",
        "Remove Network": "移除網路",
        "Rename Network...": "重新命名網路...",
        "VMnet Information": "虛擬網路資訊",
        "Restore Defaults": "還原預設值",
        "Import...": "匯入...",
        "Export...": "匯出...",
        "Automatic Settings...": "自動設定...",
        "NAT Settings...": "NAT 設定...",
        "DHCP Settings...": "DHCP 設定...",
        "Apply": "套用",
        "Workstation 25H2 or later": "Workstation 25H2 或更新版本",
    },
}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--locale", required=True, choices=["zh_CN", "zh_TW"])
    parser.add_argument("--reference", required=True, type=Path)
    parser.add_argument("--pack", required=True, type=Path, help="packs/<locale>")
    parser.add_argument("--resource-cache", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()

    reference = json.loads(args.reference.read_text(encoding="utf-8"))["keys"]
    entries = {}
    for path in (args.pack / "strings").glob("*.jsonl"):
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.strip():
                entry = json.loads(line)
                entries[entry["key"]] = entry

    mapping: dict[str, str] = {}
    if args.resource_cache.is_file():
        for source, target in json.loads(args.resource_cache.read_text(encoding="utf-8")).items():
            if source.strip() and source != target:
                mapping[source] = target

    for key, entry in reference.items():
        source = entry["source"]
        translated = entries.get(key)
        if not translated or not source.strip():
            continue
        target = translated["target"]
        if not target or target == source:
            continue
        mapping.setdefault(source, target)
        if "&" in source:
            mapping.setdefault(source.replace("&", ""), target)

    for source, target in JAPANESE_MANUAL[args.locale].items():
        mapping.setdefault(source, target)

    for source, target in MANUAL[args.locale].items():
        mapping.setdefault(source, target)

    mapping = {
        source: fix_target(source, target, args.locale)
        for source, target in mapping.items()
    }

    # Variants that owner-drawn controls may use.
    for source, target in list(mapping.items()):
        if source.endswith("..."):
            mapping.setdefault(source[:-3] + "…", target)
        if source.endswith(":"):
            mapping.setdefault(source[:-1], target)

    # The runtime now uses VMware's built-in English resources; drop any
    # Japanese source keys left over from the old resource-DLL workflow.
    mapping = {
        source: target
        for source, target in mapping.items()
        if not re.search(r"[\u3040-\u30ff]", source)
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(mapping, ensure_ascii=False), encoding="utf-8")
    print(f"{args.locale}: {len(mapping)} entries -> {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
