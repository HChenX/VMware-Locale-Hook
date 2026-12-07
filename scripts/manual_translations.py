#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Hand-authored translations for keys absent from official 17.6.4 zh_CN.

No machine translation is used.  Every entry is reviewed against the current
English source and the project glossary.
"""
from __future__ import annotations

import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

T = {
    "button.guestArmFreeBSD16_64": "FreeBSD 16 64 位 Arm",
    "button.guestArmOracle11_64": "Oracle Linux 11 64 位 Arm",
    "button.guestArmRHEL11_64": "Red Hat Enterprise Linux 11 64 位 Arm",
    "button.guestDarwin25_64": "macOS 26",
    "button.guestDarwin26_64": "macOS 27",
    "button.guestFreeBSD16_64": "FreeBSD 16 64 位",
    "button.guestOracle11_64": "Oracle Linux 11 64 位",
    "button.guestRHEL11_64": "Red Hat Enterprise Linux 11 64 位",
    "button.guestWin2028srv_64": "Windows Server 2028",
    "msg.authd.termServLaunchFailureWS": "无法打开虚拟机电源。这可能是因为您正在终端服务或远程桌面会话中运行，或者处于快速用户切换模式。\n\n有关更多信息，请参阅我们的网站“%s”。\n",
    "msg.bios.firmwareChangeNotAllowed": "仅在虚拟机关闭电源时允许更改固件",
    "msg.checkpoint.vhvNotCompatibleWithHost": "无法恢复虚拟机，因为主机虚拟机监控程序支持的嵌套虚拟化与其他虚拟化平台不兼容。\n",
    "msg.cpuid.guestOSMissingFeatures": "此虚拟机缺少%s%s%s，而 %4$s 客户机需要这些特性，因此无法打开电源。",
    "msg.cpuid.guestOSMissingFeaturesEVC": "当前 EVC 模式屏蔽了 %4$s 客户机所需的特性%s%s%s。此虚拟机无法打开电源。",
    "msg.cui.createVM.noIDEonArm": "Arm 虚拟机不支持 IDE 设备。",
    "msg.cui.createVM.shortNoIDEonArm": "Arm 虚拟机不支持此功能",
    "msg.cui.downloadMgr.toolsInstallGuide": "%s 不再为此客户机操作系统随附 VMware Tools。请参阅 %s 以安装 open-vm-tools。",
    "msg.cui.encryptedVM.oldEncryptionTypeFmt": "该虚拟机使用旧加密算法加密。您可以将其升级为使用最新支持的加密模式。但是，升级可能破坏向后兼容性，导致虚拟机无法在旧版 %s 上运行。有关详细信息，请参阅以下知识库文章：\n\n%s",
    "msg.cui.hardwareVersion.vmHW22Desc": "Workstation 25H2 或更高版本的虚拟机",
    "msg.cui.hardwareVersion.vmHW22Desc.fusion": "Fusion 25H2 或更高版本的虚拟机",
    "msg.cui.ovftool.download.noThumbprint": "无法开始下载：SSL 指纹不可用",
    "msg.cui.ovftool.upload.noThumbprint": "无法开始上传：SSL 指纹不可用",
    "msg.cui.truncatedMessageFormat": "%s...",
    "msg.disk.multiwriterDigestIncompat": "无法同时启用摘要和多写入器共享。",
    "msg.disk.vigor.revert.parentOfLinkedClone": "无法还原磁盘链，因为一个或多个链接克隆依赖于快照路径“%s”。",
    "msg.dumper.error.badMemory": "在保存虚拟机内存时检测到客户机内存错误（ECC 损坏）。请考虑更换故障内存",
    "msg.ehv.noValidLicense": "无法打开虚拟机电源，因为当前 %s 许可证不支持加密硬件虚拟化（AMD SEV 或 Intel TDX）。",
    "msg.gostable8.guest.arm-centos9-64": "CentOS 9 64 位 Arm",
    "msg.gostable8.guest.arm-debian14-64": "Debian 14.x 64 位 Arm",
    "msg.gostable8.guest.arm-freeBSD16-64": "FreeBSD 16 64 位 Arm",
    "msg.gostable8.guest.arm-oraclelinux11-64": "Oracle Linux 11 64 位 Arm",
    "msg.gostable8.guest.arm-rhel11-64": "Red Hat Enterprise Linux 11 64 位 Arm",
    "msg.gostable8.guest.arm-sles15-64": "SUSE Linux Enterprise 15 64 位 Arm",
    "msg.gostable8.guest.arm-sles16-64": "SUSE Linux Enterprise 16 64 位 Arm",
    "msg.gostable8.guest.darwin25-64": "macOS 26",
    "msg.gostable8.guest.darwin26-64": "macOS 27",
    "msg.gostable8.guest.debian14-64": "Debian 14.x 64 位",
    "msg.gostable8.guest.freeBSD16-64": "FreeBSD 16 64 位",
    "msg.gostable8.guest.oraclelinux11-64": "Oracle Linux 11 64 位",
    "msg.gostable8.guest.rhel11-64": "Red Hat Enterprise Linux 11 64 位",
    "msg.gostable8.guest.windows2025srvNext-64": "Windows Server 2028",
    "msg.guestVarCtl.cfgLimitExceeded": "客户机变量访问控制配置超出了限制（%u）。",
    "msg.keyFile.user.ring.add.password.fail": "密钥安全用户环添加密码失败：%s",
    "msg.keyFile.user.ring.create.fail": "密钥安全用户环创建失败：%s",
    "msg.migrate.RPC.enable.failure": "无法在主机上启用 RPC。\n",
    "msg.migrate.device.data.stream.failed": "无法流式传输设备数据。",
    "msg.migrate.stun.overtime.slow.diskclose": "由于磁盘关闭缓慢，迁移超时并失败。\n",
    "msg.pAndM.insufficientHotplugMemorySize": "请将客户机大小增加到至少 %uMB 以触发热插拔事件",
    "msg.pciPassthru.ignoreDmar": "此虚拟机上所有 PCI 直通设备的 DMA 重映射均被忽略。PCI 直通设备发起的 DMA 攻击无法保护此虚拟机上的数据。",
    "msg.pciPassthru.initVMFailed": "PCI 直通初始化失败。",
    "msg.pciPassthru.viommuWithP2P": "无法打开虚拟机电源，因为 IOMMU 虚拟化与设备点对点 (P2P) 不兼容。要打开虚拟机电源，请禁用虚拟 IOMMU 或禁止 P2P。",
    "msg.sev.init.esDisabled": "无法打开 SEV-ES 虚拟机电源，因为已启用 SEV-SNP。",
    "msg.sev.snp.finishLaunchFailure": "在启用 ID 块验证的情况下，SEV-SNP 完成客户机启动失败。虚拟机现在将关闭电源。",
    "msg.snapshot.enc.safe": "存在快照时无法修改虚拟机加密状态。",
    "msg.snapshot.enc.safeClone": "无法修改链接克隆的虚拟机加密状态。",
    "msg.snapshot.vigor.repairNativeCheck.error": "检查虚拟机原生快照损坏情况失败：%s。",
    "msg.snapshot.vigor.repairNativeRepair.error": "修复虚拟机原生快照损坏失败：%s。",
    "msg.tdx.attestationRequired": "无法打开此虚拟机电源，因为其配置为在未注册 SGX 的情况下使用 TDX。",
    "msg.tdx.hpetRequired": "无法打开此虚拟机电源，因为其配置为使用 TDX，而 TDX 需要高精度事件计时器 (HPET) 设备。",
    "msg.timeTracker.computeBusMultiplier.tdxEnabled": "无法打开虚拟机电源，因为 Intel TDX 与非默认总线倍频不兼容。",
    "msg.uefi.secureboot.lockdown.incorrectHWVersion": "已启用 UEFI 安全启动锁定模式，但此硬件版本不支持该模式。\n虚拟机现在将关闭电源。",
    "msg.uefi.secureboot.lockdown.noFv": "此虚拟机已启用 UEFI 安全启动锁定模式，但配置的 EFI 映像不包含所需的部分。",
    "msg.uefi.secureboot.lockdown.noMeasuredFv": "此机密虚拟机已启用 UEFI 安全启动锁定模式，但配置的 EFI 映像不包含测量变量部分。",
    "msg.uefi.secureboot.lockdown.sbDisabled": "已启用 UEFI 安全启动锁定模式，但未启用 UEFI 安全启动。\n虚拟机现在将关闭电源。",
    "msg.vmrun.err.duplicatePorts": "存在重复的端口",
    "msg.vmrun.err.failedHostConnect": "无法连接到主机。",
    "msg.vmrun.err.failedRefreshNATConfig": "刷新 NAT 配置失败",
    "msg.vmrun.err.failedToDeletePortForwarding": "删除端口转发失败",
    "msg.vmrun.err.failedToInitializeVix": "%s 无法启动。请确保已正确安装 %s，并且系统上有足够的资源。\n",
    "msg.vmrun.err.invalidGuestIP": "客户机 IP 无效",
    "msg.vmrun.err.invalidGuestPort": "客户机端口无效",
    "msg.vmrun.err.invalidHostNetwork": "主机网络无效",
    "msg.vmrun.err.invalidHostPort": "协议无效",
    "msg.vmrun.err.invalidVmnetNAT": "只能将一个网络设置为 NAT",
    "msg.vmrun.err.invalidVmnetType": "主机网络类型不是 NAT",
    "msg.vmrun.err.missingOperationName": "缺少操作名称\n",
    "msg.vmrun.err.noCommandProvided": "未提供命令",
    "msg.vmrun.err.noVmnetNameProvided": "未提供主机网络名称",
    "msg.vmrun.err.noVmnetTypeProvided": "未提供主机网络类型",
    "msg.vmrun.err.specifyHostType": "如果连接到 Server 1.0，必须使用 -T 选项指定主机类型“server1”。\n",
    "msg.vmrun.err.unrecognizedCommand": "无法识别的命令：%s",
    "msg.vmrun.err.wrongVmnetType": "主机网络类型错误",
    "msg.vmrun.prompt.hostPassword": "主机密码：",
    "msg.vmrun.prompt.hostUser": "主机用户：",
    "msg.vmrun.report.guestReturnCode": "客户机程序退出，退出代码非零：%d\n",
    "msg.vmrun.usage.addSharedFolder": "添加主机-客户机共享文件夹",
    "msg.vmrun.usage.captureScreen": "将虚拟机屏幕捕获到本地文件",
    "msg.vmrun.usage.checkToolsStateVMCommand": "检查当前 Tools 状态",
    "msg.vmrun.usage.cloneVMCommand": "创建虚拟机的副本",
    "msg.vmrun.usage.connectNamedDevice": "在客户机操作系统中连接指定设备",
    "msg.vmrun.usage.copyFileFromGuestToHost": "将文件从客户机操作系统复制到主机操作系统",
    "msg.vmrun.usage.copyFileFromHostToGuest": "将文件从主机操作系统复制到客户机操作系统",
    "msg.vmrun.usage.createDirectoryInGuest": "在客户机操作系统中创建目录",
    "msg.vmrun.usage.createTempFileInGuest": "在客户机操作系统中创建临时文件",
    "msg.vmrun.usage.deleteDirectoryInGuest": "删除客户机操作系统中的目录",
    "msg.vmrun.usage.deleteFileInGuest": "删除客户机操作系统中的文件",
    "msg.vmrun.usage.deletePortForwarding": "删除主机网络上的端口转发",
    "msg.vmrun.usage.deleteSnapshot": "从虚拟机中移除快照",
    "msg.vmrun.usage.deleteVMCommand": "删除虚拟机",
    "msg.vmrun.usage.directoryExistsInGuest": "检查客户机操作系统中是否存在目录",
    "msg.vmrun.usage.directoryPath": "客户机中的目录路径",
    "msg.vmrun.usage.disableSharedFolders": "在客户机中禁用共享文件夹",
    "msg.vmrun.usage.disconnectNamedDevice": "在客户机操作系统中断开指定设备",
    "msg.vmrun.usage.downloadPhotonVM": "下载 Photon 虚拟机",
    "msg.vmrun.usage.enableSharedFolders": "在客户机中启用共享文件夹",
    "msg.vmrun.usage.fileExistsInGuest": "检查客户机操作系统中是否存在文件",
    "msg.vmrun.usage.getGuestIPAddress": "获取客户机的 IP 地址",
    "msg.vmrun.usage.installtools": "在客户机中安装 Tools",
    "msg.vmrun.usage.killProcessInGuest": "终止客户机操作系统中的进程",
    "msg.vmrun.usage.listDirectoryInGuest": "列出客户机操作系统中的目录",
    "msg.vmrun.usage.listHostNetwork": "列出主机上的所有网络",
    "msg.vmrun.usage.listPortForwarding": "列出主机网络上的所有端口转发",
    "msg.vmrun.usage.listProcessesInGuest": "列出客户机操作系统中正在运行的进程",
    "msg.vmrun.usage.listSnapshots": "列出虚拟机中的所有快照",
    "msg.vmrun.usage.listVM": "列出所有正在运行的虚拟机",
    "msg.vmrun.usage.orVMTMFile": "或 vmtm 文件",
    "msg.vmrun.usage.pathInGuest": "客户机中的路径",
    "msg.vmrun.usage.pathOnHost": "主机上的路径",
    "msg.vmrun.usage.pathToVMXFile": "vmx 文件路径",
    "msg.vmrun.usage.pause": "暂停虚拟机",
    "msg.vmrun.usage.readVariable": "读取虚拟机状态中的变量",
    "msg.vmrun.usage.removeSharedFolder": "移除主机-客户机共享文件夹",
    "msg.vmrun.usage.renameFileInGuest": "重命名客户机操作系统中的文件",
    "msg.vmrun.usage.resetVMOrTeam": "重置虚拟机或团队",
    "msg.vmrun.usage.revertToSnapshot": "将虚拟机状态设置为快照",
    "msg.vmrun.usage.runProgramInGuest": "在客户机操作系统中运行程序",
    "msg.vmrun.usage.runScriptInGuest": "在客户机操作系统中运行脚本",
    "msg.vmrun.usage.setPortForwarding": "添加或更新主机网络上的端口转发",
    "msg.vmrun.usage.setSharedFolderState": "修改主机-客户机共享文件夹",
    "msg.vmrun.usage.snapshot": "创建虚拟机快照",
    "msg.vmrun.usage.startVMOrTeam": "启动虚拟机或团队",
    "msg.vmrun.usage.stopVMOrTeam": "停止虚拟机或团队",
    "msg.vmrun.usage.suspendVMOrTeam": "挂起虚拟机或团队",
    "msg.vmrun.usage.typeKeystrokesInGuest": "在客户机操作系统中键入按键",
    "msg.vmrun.usage.unpause": "取消暂停虚拟机",
    "msg.vmrun.usage.upgradevm": "升级虚拟机文件格式和虚拟硬件",
    "msg.vmrun.usage.vmnetName": "主机网络名称",
    "msg.vmrun.usage.writeVariable": "写入虚拟机状态中的变量",
    "msg.vmui.statusVM.vmCreateDate": "创建时间：",
    "msg.vmui.statusVM.vmLastPowerRequestTimestamp": "上次请求开机时间：",
    "msg.vmui.vmuiStatusFolder.detail.notes": "备注",
    "msg.vpmc.tdx": "启用了 TDX 的虚拟机不支持虚拟化性能计数器。",
    "msg.wui.dialog.USBIconPickerImpl.bluetooth": "蓝牙",
    "msg.wui.ellipsizedText": "%s...",
    "msg.wui.proppage.advanced.memTrim": "允许&内存页面修剪",
    "msg.wui.proppage.advanced.sideChannelMitigations": "为启用了 Hyper-V 的主机启用&侧信道缓解",
    "msg.wui.proppage.metadata.PortTooLarge": "设备端口号无效。端口号必须介于 %d 和 %d 之间。",
    "msg.wui.proppage.metadata.dateTimeFormat": "%s %s",
    "msg.wui.proppage.metadata.lblAuthor": "作者(&A)：",
    "msg.wui.proppage.metadata.lblCreatedOn": "创建时间(&C)：",
    "msg.wui.proppage.metadata.lblVersion": "版本(&V)：",
    "msg.wui.proppage.metadata.mainGroup": "元数据",
    "msg.wui.proppage.metadata.noPort": "必须指定端口号。",
    "msg.wui.proppage.metadata.notesGroup": "备注(&N)",
    "msg.wui.proppage.metadata.portLabel": "虚拟设备访问虚拟机内部的&端口：",
    "msg.wui.proppage.metadata.portLabelAcc": "端口号",
    "msg.wui.proppage.metadata.summaryFmt": "端口：%u",
    "msg.wui.proppage.metadata.title": "元数据",
    "msg.wui.proppage.metadata.unknownDate": "(未知)",
    "msg.wui.proppage.usb.usb32": "USB 3.2",
    "msg.wui.tooltip.title.generic": "应用程序消息",
    "msg.wui.wizard.encryption.description": "此客户机操作系统需要虚拟 TPM（受信任的平台模块）。\n\n虚拟 TPM 的数据必须使用密码加密。请务必将此密码记录在安全的位置。没有该密码，您将无法使用此虚拟机。",
}


def main() -> int:
    reference = json.loads((ROOT / "reference.json").read_text(encoding="utf-8"))["keys"]
    queue = json.loads((ROOT / "build" / "official-import" / "manual-queue.json").read_text(encoding="utf-8"))["items"]
    missing = []
    records = []
    for item in queue:
        key = item["key"]
        source = reference[key]["source"]
        if not source.strip():
            continue
        target = T.get(key)
        if target is None:
            missing.append(key)
            continue
        records.append(
            {
                "key": key,
                "source": source,
                "target": target,
                "module": item.get("module", ""),
                "status": "reviewed",
                "channel": "catalog",
                "note": "manual translation; official 17.6.4 has no matching text",
                "sourceHash": hashlib.sha256(source.encode("utf-8")).hexdigest()[:16],
            }
        )
    out = ROOT / "packs" / "zh_CN" / "strings" / "catalog-manual.jsonl"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(json.dumps(record, ensure_ascii=False) for record in records) + "\n", encoding="utf-8")
    print(f"wrote {len(records)} manual entries -> {out}")
    if missing:
        print(f"missing {len(missing)} translations:")
        for key in missing:
            print("  " + key)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
