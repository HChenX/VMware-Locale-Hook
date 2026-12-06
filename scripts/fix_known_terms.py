#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Apply reviewed terminology corrections to the shipped packs and text maps."""
from __future__ import annotations

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

TERMS = {
    "zh_CN": [
        ("VMware 工作站", "VMware Workstation"),
        ("客户操作系统", "客户机操作系统"),
        ("VMware 工具", "VMware Tools"),
        ("虚拟机器", "虚拟机"),
        ("虚拟计算机", "虚拟机"),
    ],
    "zh_TW": [
        ("VMware 工作站", "VMware Workstation"),
        ("客戶作業系統", "客體作業系統"),
        ("來賓作業系統", "客體作業系統"),
        ("VMware 工具", "VMware Tools"),
        ("首選項", "偏好設定"),
        (r"虛擬機(?!器)", "虛擬機器"),
    ],
}

FIX_KEYS = {
    "zh_CN": {
        "msg.vmhs.maxOpenVMs": "此 %1$s 实例中已打开最多个数的标准虚拟机。\n您必须先关闭一些虚拟机，才能打开新的虚拟机，或者运行另一个 %1$s 实例。",
        "msg.vmui.statusVM.power.suspended": "已挂起",
        "msg.vmui.menu.file.scanvms": "扫描虚拟机(&S)...",
        "msg.vmui.menu.folder.autoscanvm": "扫描虚拟机(&S)...",
    },
    "zh_TW": {
        "msg.vmhs.maxOpenVMs": "此 %1$s 執行個體中已開啟最多數量的標準虛擬機器。\n您必須先關閉一些虛擬機器，才能開啟新的虛擬機器，或執行另一個 %1$s 執行個體。",
        "msg.vmui.statusVM.power.suspended": "已暫停",
        "msg.vmui.statusFolder.nodeState.paused": "已暫停",
        "msg.vmui.menu.file.scanvms": "掃描虛擬機器(&S)...",
        "msg.vmui.menu.folder.autoscanvm": "掃描虛擬機器(&S)...",
    },
}

PASSWORD = {"zh_CN": "密码(&P)：", "zh_TW": "密碼(&P)："}
USERNAME = {"zh_CN": "用户名(&U)：", "zh_TW": "使用者名稱(&U)："}

REMOVE = {
    "zh_CN": ("删除(&R)", "移除(&R)"),
    "zh_TW": ("刪除(&R)", "移除(&R)"),
}

EXCEPTIONS = {
    "zh_CN": [
        {
            "key": "msg.vmui.menu.cnxPopup.remove",
            "rule": "same-source",
            "reason": "Connection removal uses 移除; inventory/file removal uses 删除. The English source is identical, so the variant is intentional.",
        },
        {
            "key": "msg.vmui.menu.cnxPopup.remove",
            "rule": "text-map",
            "reason": "The flat source map cannot carry both 移除 and 删除 for '&Remove'; this key is driven by the vmsg catalog, so the map's generic 删除 is acceptable.",
        },
    ],
    "zh_TW": [
        {
            "key": "msg.vmui.menu.cnxPopup.remove",
            "rule": "same-source",
            "reason": "Connection removal uses 移除; inventory/file removal uses 刪除. The English source is identical, so the variant is intentional.",
        },
        {
            "key": "msg.vmui.menu.cnxPopup.remove",
            "rule": "text-map",
            "reason": "The flat source map cannot carry both 移除 and 刪除 for '&Remove'; this key is driven by the vmsg catalog, so the map's generic 刪除 is acceptable.",
        },
    ],
}


def apply_terms(locale: str, value: str) -> str:
    for old, new in TERMS[locale]:
        if old.startswith("虛擬機"):
            value = re.sub(old, new, value)
        else:
            value = value.replace(old, new)
    return value


def fix_entries(locale: str):
    pack = ROOT / "packs" / locale / "strings"
    changed = 0
    for path in sorted(pack.glob("*.jsonl")):
        records = []
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            entry = json.loads(line)
            target = entry.get("target", "")
            source = entry.get("source", "")
            original = target
            target = apply_terms(locale, target)
            if entry["key"] in FIX_KEYS[locale]:
                target = FIX_KEYS[locale][entry["key"]]
            if entry["key"] in ("msg.vmui.dialog.login.password", "msg.wui.dialog.downloadCredentials.lblPassword",
                                "msg.wui.dlg.autologinAcct.password", "msg.wui.dlgPassword.password",
                                "msg.wui.proppage.updatesSettings.lblPassword", "msg.wui.proppage.vncDisplay.lblPassword",
                                "msg.wui.wizard.upload.cnxCredentials.passwordLabel"):
                target = PASSWORD[locale]
            if entry["key"] in ("msg.vmui.dialog.login.user", "msg.wui.dialog.configSSH.user",
                                "msg.wui.dlg.autologinAcct.username", "msg.wui.dlgPassword.username",
                                "msg.wui.wizard.upload.cnxCredentials.usernameLabel"):
                target = USERNAME[locale]
            if source.strip() == "&Remove":
                target = REMOVE[locale][1] if entry["key"] == "msg.vmui.menu.cnxPopup.remove" else REMOVE[locale][0]
            if target != original:
                entry["target"] = target
                changed += 1
            records.append(json.dumps(entry, ensure_ascii=False))
        path.write_text("\n".join(records) + "\n", encoding="utf-8")
    return changed


def fix_map(locale: str):
    path = ROOT / "packs" / locale / "text-map.json"
    mapping = json.loads(path.read_text(encoding="utf-8"))
    for key, value in list(mapping.items()):
        mapping[key] = apply_terms(locale, value)
    # Reconcile with the pack: the pack is the source of truth for known keys.
    for path_in in sorted((ROOT / "packs" / locale / "strings").glob("*.jsonl")):
        for line in path_in.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            entry = json.loads(line)
            if entry.get("source", "").strip() and entry.get("target", "").strip():
                mapping[entry["source"]] = entry["target"]
    # Japanese source keys are no longer used now that the runtime uses
    # VMware's built-in English resources; keep the map English-only.
    kana = re.compile(r"[\u3040-\u30ff]")
    mapping = {source: target for source, target in mapping.items() if not kana.search(source)}
    path.write_text(json.dumps(mapping, ensure_ascii=False), encoding="utf-8")
    return len(mapping)


def main() -> int:
    for locale in ("zh_CN", "zh_TW"):
        changed = fix_entries(locale)
        total = fix_map(locale)
        (ROOT / "packs" / locale / "audit-exceptions.json").write_text(
            json.dumps({"schema": 1, "exceptions": EXCEPTIONS[locale]}, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        print(locale, "changed entries", changed, "map entries", total)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
