#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Add reviewed English dialog/menu strings to the runtime text bridge."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

TRANSLATIONS = {
    "&Alter this virtual machine": "更改此虚拟机(&A)",
    "&Clear Messages": "清除消息(&C)",
    "&Create a New VM...": "新建虚拟机(&N)...",
    "&Create a new clone of this virtual machine": "创建此虚拟机的新克隆(&C)",
    "&Custom (advanced)": "自定义(&C)（高级）",
    "&Customize Hardware...": "自定义硬件(&C)...",
    "&Drive:": "驱动器(&D)：",
    "&Enable this share": "启用此共享(&E)",
    "&File name:": "文件名(&F)：",
    "&Force Disconnect": "强制断开(&F)",
    "&Full name:": "全名(&F)：",
    "&Hardware compatibility:": "硬件兼容性(&H)：",
    "&Hide Icon": "隐藏图标(&H)",
    "&Inventory Location": "清单位置(&I)",
    "&LSI Logic": "LSI Logic(&L)",
    "&List": "列表(&L)",
    "&Map...": "映射(&M)...",
    "&Open Downloads": "打开下载(&O)",
    "&Open Message Log": "打开消息日志(&O)",
    "&Open a VM...": "打开虚拟机(&O)...",
    "&Open drive in Windows Explorer after mapping": "映射后在 Windows 资源管理器中打开驱动器(&O)",
    "&Paravirtualized SCSI": "半虚拟化 SCSI(&P)",
    "&Power on this virtual machine after creation": "创建后开启此虚拟机(&P)",
    "&Remove from the Library": "从库中移除(&R)",
    "&Secure Boot": "安全启动(&S)",
    "&Stop Movie Capture": "停止影片捕获(&S)",
    "&Typical (recommended)": "典型(&T)（推荐）",
    "&Version of Windows to install": "要安装的 Windows 版本(&V)",
    "&Virtual machine name:": "虚拟机名称(&V)：",
    "&Volume:": "卷(&V)：",
    "(What's this?)": "（这是什么？）",
    "(optional)": "（可选）",
    "Additional attributes": "其他属性",
    "B&usLogic": "BusLogic(&U)",
    "BI&OS": "BIOS(&O)",
    "Begin": "开始",
    "C&ustom": "自定义(&U)",
    "Change the hardware configuration of this virtual machine. Some hardware capabilities may be removed or altered.": "更改此虚拟机的硬件配置。某些硬件功能可能会被移除或更改。",
    "Clone this virtual machine before altering the hardware configuration. The original virtual machine will remain unaltered.": "在更改硬件配置之前克隆此虚拟机。原始虚拟机将保持不变。",
    "Commit": "提交",
    "Compatible products:": "兼容产品：",
    "Confir&m:": "确认(&M)：",
    "Connect the guest operating system to a private virtual network on the host computer.": "将客户机操作系统连接到主机上的专用虚拟网络。",
    "Create New Directory": "新建目录",
    "Create a virtual machine with advanced options, such as a SCSI controller type, virtual disk type and compatibility with older VMware products.": "使用高级选项创建虚拟机，例如 SCSI 控制器类型、虚拟磁盘类型以及与旧版 VMware 产品的兼容性。",
    "Disconnect Virtual Disk": "断开虚拟磁盘",
    "Do no&t use a network connection": "不使用网络连接(&T)",
    "E&SX Server": "ESX 服务器(&S)",
    "Enter the driver location for Easy Install:": "输入 Easy Install 的驱动程序位置：",
    "Give the guest operating system access to the host computer's Wi-Fi or Ethernet network connection using the host's IP address.": "使用主机的 IP 地址，让客户机操作系统访问主机的 Wi-Fi 或以太网连接。",
    "Give the guest operating system direct access to an external Ethernet network. The guest must have its own IP address on the external network.": "让客户机操作系统直接访问外部以太网。客户机必须在外部网络上拥有自己的 IP 地址。",
    "Guest OS recommended minimum:": "客户机操作系统建议最低内存：",
    "I will in&stall the operating system later.": "我稍后将安装操作系统(&S)。",
    "I/O controller types": "I/O 控制器类型",
    "Ico&ns": "图标(&N)",
    "Install from:": "安装自：",
    "Installer &disc:": "安装光盘(&D)：",
    "Installer disc i&mage file (iso):": "安装光盘映像文件(&M) (iso)：",
    "LSI Logic &SAS": "LSI Logic SAS(&S)",
    "Limitations:": "限制：",
    "Log on &automatically (requires a password)": "自动登录(&A)（需要密码）",
    "Map Virtual Disk": "映射虚拟磁盘",
    "Map or Disconnect Virtual Disks": "映射或断开虚拟磁盘",
    "Map to": "映射到",
    "Mapped virtual disks": "已映射的虚拟磁盘",
    "Maximum recommended memory:": "建议最大内存：",
    "N&ame": "名称(&A)",
    "Number of &cores per processor:": "每个处理器的核心数(&C)：",
    "Number of &processors:": "处理器数量(&P)：",
    "Open file in &read-only mode (recommended)": "以只读模式打开文件(&R)（推荐）",
    "Path / Value": "路径/值",
    "Re&name...": "重命名(&N)...",
    "Recommended memory:": "建议内存：",
    "Rollback": "回滚",
    "SCSI Controller:": "SCSI 控制器：",
    "Select a &datastore in which to store the virtual machine files:": "选择用于存储虚拟机文件的数据存储(&D)：",
    "Select a location to scan:": "选择要扫描的位置：",
    "Select a virtual disk file and associated volume to map to a drive on your machine. When mapped, this drive is available to the guest operating system.": "选择要映射到计算机驱动器的虚拟磁盘文件和关联卷。映射后，客户机操作系统可以使用此驱动器。",
    "Set": "设置",
    "Target Virtual Machine": "目标虚拟机",
    "The default location can be changed at Edit > Preferences.": "默认位置可在“编辑 > 首选项”中更改。",
    "The virtual machine will be created with a blank hard disk.": "将使用空硬盘创建虚拟机。",
    "This password is for both user and root accounts.": "此密码用于用户和 root 帐户。",
    "This wizard will guide you through the steps of adding a new shared folder to your virtual machine.": "此向导将引导您完成向虚拟机添加新共享文件夹的步骤。",
    "Total processor cores:": "处理器核心总数：",
    "Transaction": "事务",
    "Unset": "未设置",
    "Use &host-only networking": "使用仅主机网络(&H)",
    "Use b&ridged networking": "使用桥接网络(&R)",
    "Use n&etwork address translation (NAT)": "使用网络地址转换 (&N)",
    "VMDB Viewer": "VMDB 查看器",
    "Virtual disk": "虚拟磁盘",
    "Virtual machine hardware compatibility": "虚拟机硬件兼容性",
    "Welcome to the Add Shared Folder Wizard": "欢迎使用添加共享文件夹向导",
    "Windows product &key": "Windows 产品密钥(&K)",
    "browse": "浏览",
    "&Delete": "删除(&D)",
    "&Go to Snapshot": "转到快照(&G)",
    "This wizard will guide you through the steps of adding a new shared folder to your virtual machine.": "此向导将引导您完成向虚拟机添加新共享文件夹的步骤。",
    "Select a virtual disk file and associated volume to map to a drive on your machine. When mapped, this drive is available in Windows Explorer.": "选择要映射到计算机驱动器的虚拟磁盘文件和关联卷。映射后，此驱动器可在 Windows 资源管理器中访问。",
    "There was a problem disconnecting drive %c:. The drive may be in use.\n\nYou can force this drive to be disconnected, but any applications using it may behave unpredictably after the disconnect.": "断开驱动器 %c: 时出现问题。该驱动器可能正在使用中。\n\n您可以强制断开此驱动器，但使用它的应用程序在断开后可能表现异常。",
    "&Remember the password on this machine in Credential Manager": "在凭据管理器中记住此计算机上的密码(&R)",
    "&Take Snapshot of This Virtual Machine...": "拍摄此虚拟机的快照(&T)...",
    "&Virtual machine name": "虚拟机名称(&V)",
    "A full clone is a complete copy of the original virtual machine at its current state. This virtual machine is fully independent, but requires more disk space to store.": "完整克隆是原始虚拟机当前状态的完整副本。此虚拟机完全独立，但需要更多磁盘空间来存储。",
    "A linked clone is a reference to the original virtual machine and requires less disk space to store. However, it cannot run without access to the original virtual machine.": "链接克隆是对原始虚拟机的引用，需要较少的磁盘空间来存储。但是，如果无法访问原始虚拟机，它就无法运行。",
    "An existing &snapshot (powered off only):": "现有快照(&S)（仅限已关闭电源）：",
    "Cl&one This Snapshot...": "克隆此快照(&O)...",
    "Cl&one This Virtual Machine...": "克隆此虚拟机(&O)...",
    "Clone from": "克隆来源",
    "Clone method": "克隆方法",
    "Create a &full clone": "创建完整克隆(&F)",
    "Create a &linked clone": "创建链接克隆(&L)",
    "Creating a linked clone from the current state will create a new snapshot.": "从当前状态创建链接克隆将创建一个新快照。",
    "Delete Recording and &Children": "删除录制及其子项(&C)",
    "Delete Snapshot and &Children": "删除快照及其子项(&C)",
    "Enter Password": "输入密码",
    "Suspended screenshot": "挂起时的屏幕截图",
    "The &current state in the virtual machine": "虚拟机中的当前状态(&C)",
    "This virtual machine is encrypted.\nYou must enter its password to continue.": "此虚拟机已加密。\n您必须输入其密码才能继续。",
    "This wizard will help you create a copy of this virtual machine.\n\nIf you intend for other users to create clones from this virtual machine, you should enable template mode under VM > Settings > Options > Advanced.": "此向导将帮助您创建此虚拟机的副本。\n\n如果您希望其他用户从此虚拟机创建克隆，应在“虚拟机 > 设置 > 选项 > 高级”中启用模板模式。",
    "recording": "录制",
    "snapshot": "快照",
    "snapshot/recording": "快照/录制",
}


def key_for(module: str, source: str) -> str:
    digest = hashlib.sha1(source.encode("utf-8")).hexdigest()[:10]
    return f"ui.{module}.{digest}"


def write_pack(locale: str, converter):
    records = []
    for source, target in TRANSLATIONS.items():
        if locale == "zh_TW" and converter is not None:
            target = converter(target)
        records.append(
            {
                "key": key_for("vmapputil.dll", source),
                "source": source,
                "target": target,
                "module": "vmapputil.dll",
                "status": "reviewed",
                "channel": "ui",
                "note": "English dialog/menu resource",
                "sourceHash": hashlib.sha256(source.encode("utf-8")).hexdigest()[:16],
            }
        )
    path = ROOT / "packs" / locale / "strings" / "ui-resources.jsonl"
    path.write_text(
        "\n".join(json.dumps(record, ensure_ascii=False) for record in records) + "\n",
        encoding="utf-8",
    )
    print(locale, "wrote", len(records), "->", path)


def main() -> int:
    converter = None
    try:
        import opencc

        converter = opencc.OpenCC("s2twp").convert
    except Exception:
        converter = None
    write_pack("zh_CN", None)
    if converter is not None:
        write_pack("zh_TW", converter)
    else:
        print("opencc unavailable; skipped zh_TW")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
