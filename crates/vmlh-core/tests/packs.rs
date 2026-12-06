use std::collections::BTreeMap;
use std::fs;

use tempfile::tempdir;
use vmlh_core::pack::{compose, Entry, Manifest, Pack};
use vmlh_core::vmsg::Vmsg;

fn manifest(id: &str, locale: &str, priority: i32) -> Manifest {
    Manifest {
        schema: vmlh_core::SCHEMA_VERSION,
        id: id.to_string(),
        locale: locale.to_string(),
        aliases: Vec::new(),
        display_name: String::new(),
        english_name: String::new(),
        version: "0.1.0".to_string(),
        requires: Default::default(),
        extends: Vec::new(),
        priority,
        source_language: "en".to_string(),
        catalog: "vmware.vmsg".to_string(),
        resources: BTreeMap::new(),
        license: String::new(),
        authors: Vec::new(),
        notes: String::new(),
    }
}

#[test]
fn pack_loads_jsonl_and_composes() {
    let dir = tempdir().unwrap();
    let pack_dir = dir.path().join("zh_CN");
    fs::create_dir_all(pack_dir.join("strings")).unwrap();
    fs::write(
        pack_dir.join("pack.json"),
        serde_json::to_vec(&manifest("zh_CN", "zh_CN", 100)).unwrap(),
    )
    .unwrap();
    let entries = [
        Entry {
            key: "button.ok".to_string(),
            source: "OK".to_string(),
            target: "确定".to_string(),
            module: "vmware.exe".to_string(),
            status: "translated".to_string(),
            channel: "catalog".to_string(),
            note: String::new(),
            source_hash: String::new(),
        },
        Entry {
            key: "button.cancel".to_string(),
            source: "Cancel".to_string(),
            target: "取消".to_string(),
            module: "vmware.exe".to_string(),
            status: "todo".to_string(),
            channel: "catalog".to_string(),
            note: String::new(),
            source_hash: String::new(),
        },
    ];
    let jsonl = entries
        .iter()
        .map(|entry| serde_json::to_string(entry).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(pack_dir.join("strings").join("main.jsonl"), jsonl).unwrap();

    let pack = Pack::load(&pack_dir).unwrap();
    assert_eq!(pack.entries.len(), 2);
    let result = compose(&[pack], None);
    assert_eq!(result.vmsg.get("button.ok"), Some("确定"));
    assert_eq!(
        result.vmsg.get("button.cancel"),
        None,
        "todo entries are not emitted"
    );
}

#[test]
fn raw_vmsg_pack_is_supported() {
    let dir = tempdir().unwrap();
    let pack_dir = dir.path().join("legacy");
    fs::create_dir_all(&pack_dir).unwrap();
    fs::write(
        pack_dir.join("pack.json"),
        serde_json::to_vec(&manifest("legacy", "ja", 100)).unwrap(),
    )
    .unwrap();
    fs::write(pack_dir.join("vmware.vmsg"), "button.ok = \"OK\"\r\n").unwrap();
    let pack = Pack::load(&pack_dir).unwrap();
    assert_eq!(pack.entries.len(), 1);
    assert_eq!(pack.entries["button.ok"].target, "OK");
    let result = compose(&[pack], None);
    let bytes = result.vmsg.to_bytes();
    let reparsed = Vmsg::parse(&bytes).unwrap();
    assert_eq!(reparsed.get("button.ok"), Some("OK"));
}
