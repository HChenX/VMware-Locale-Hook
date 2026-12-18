use std::path::PathBuf;

use vmlh_core::pack::{compose, Pack};

const KEYS_ADDED_FOR_26H2: [&str; 32] = [
    "button.cui.changeCredentials.change",
    "button.cui.changeCredentials.dontChange",
    "msg.cpuid.badMask",
    "msg.cui.changeCredentials.prompt",
    "msg.cui.emptyTicketWasReturned",
    "msg.cui.vmDevice.usb.name",
    "msg.cui.vmsettings.memory.noHotAddStep",
    "msg.migrate.group.rejectDiskOpen",
    "msg.panic.requestSupport.withLog",
    "msg.panic.requestSupport.withoutLogCollectDiagnostics",
    "msg.pciPassthru.maxDevices",
    "msg.serial.network.gai.forbiddenAddress",
    "msg.vmui.collectSupportData.progressMessage",
    "msg.vmx.invalidNetworkSystemCpuResValue",
    "msg.vmx.pciPassthru.checkpoint.earlyNotify.notReady",
    "msg.vmx.pciPassthru.checkpoint.earlyNotify.notSupported",
    "msg.vmx.pciPassthru.checkpoint.notSupported",
    "msg.vmx.plugin.vmiop.checkpoint.earlyNotify.notPossible",
    "msg.vmx.plugin.vmiop.checkpoint.immediateStun.notSupported",
    "msg.vmx.ticket.random",
    "msg.vmx.ticket.tooManyOutstanding",
    "msg.wui.proppage.advanced.autoDiskCleanUp.tooltip",
    "msg.wui.proppage.advanced.memTrim.tooltip",
    "msg.wui.proppage.advanced.templateVM.tooltip",
    "msg.wui.proppage.sharedFolder.columnPermissions",
    "msg.wui.proppage.sharedFolder.permission.readOnly",
    "msg.wui.proppage.sharedFolder.permission.readOnlyAbbreviation",
    "msg.wui.proppage.sharedFolder.permission.readWrite",
    "msg.wui.proppage.sharedFolder.permission.readWriteAbbreviation",
    "msg.wui.proppage.sharedFolder.permission.writeOnly",
    "msg.wui.proppage.sharedFolder.permission.writeOnlyAbbreviation",
    "msg.wui.proppage.sharedFolder.tooltipFmt",
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

#[test]
fn repository_packs_include_the_26h2_gap_translations() {
    for locale in ["zh_CN", "zh_TW"] {
        let pack = Pack::load(&repository_root().join("packs").join(locale)).unwrap();
        assert_eq!(pack.entries.len(), 7123, "{locale} entry count");

        let result = compose(&[pack], None);
        assert_eq!(result.vmsg.len(), 6939, "{locale} catalog size");
        for key in KEYS_ADDED_FOR_26H2 {
            let value = result
                .vmsg
                .get(key)
                .unwrap_or_else(|| panic!("{locale} is missing {key}"));
            assert!(
                !value.trim().is_empty(),
                "{locale} has an empty target for {key}"
            );
        }
    }
}

#[test]
fn repository_packs_keep_the_reviewed_fixes() {
    let cn = Pack::load(&repository_root().join("packs").join("zh_CN")).unwrap();
    let cn = compose(&[cn], None);
    let get = |key: &str| {
        cn.vmsg
            .get(key)
            .unwrap_or_else(|| panic!("zh_CN is missing {key}"))
    };

    assert!(get("msg.vvtd.dvxNotSupported").contains("DirectPath"));
    assert!(get("msg.e.invalidCompressionLevel").contains("%1$d"));
    assert!(get("msg.checkpoint.inConsistentCoresPerSocket").contains("%1$u"));
    assert!(get("msg.vmui.wsProFmt").contains("%1$s"));
    assert!(get("msg.disk.rdonlyNeedsRepair").contains("重试"));
    assert_eq!(
        get("msg.wui.proppage.sharedFolder.permission.readWrite"),
        "读写"
    );
    assert_eq!(
        get("msg.wui.proppage.sharedFolder.permission.writeOnlyAbbreviation"),
        "W"
    );
    assert_eq!(
        get("msg.wui.proppage.metadata.portLabel"),
        "虚拟设备在虚拟机内部的访问端口(&P)："
    );

    let tw_pack = Pack::load(&repository_root().join("packs").join("zh_TW")).unwrap();
    for key in [
        "msg.wui.proppage.sharedFolder.columnPermissions",
        "msg.wui.proppage.sharedFolder.permission.readOnly",
        "msg.wui.proppage.advanced.templateVM",
    ] {
        assert_eq!(
            tw_pack.entries[key].status, "reviewed",
            "{key} must be marked as manually reviewed"
        );
    }
    let tw = compose(&[tw_pack], None);
    let get_tw = |key: &str| {
        tw.vmsg
            .get(key)
            .unwrap_or_else(|| panic!("zh_TW is missing {key}"))
    };
    assert_eq!(
        get_tw("msg.wui.proppage.sharedFolder.permission.readWrite"),
        "讀寫"
    );
    assert_eq!(
        get_tw("msg.wui.proppage.sharedFolder.permission.readOnly"),
        "唯讀"
    );
    assert_eq!(
        get_tw("msg.wui.proppage.sharedFolder.columnPermissions"),
        "權限"
    );
    assert_eq!(
        get_tw("msg.wui.proppage.advanced.templateVM"),
        "將此虛擬機器用作連結克隆範本(&T)"
    );
    assert!(get_tw("msg.wui.proppage.advanced.memTrim.tooltip").contains("客體"));
}
