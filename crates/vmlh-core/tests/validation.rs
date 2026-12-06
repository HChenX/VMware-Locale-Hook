use std::collections::BTreeMap;

use vmlh_core::extract::{scan_bytes, Reference};
use vmlh_core::validate::{check_catalog, parse_args};
use vmlh_core::vmsg::Vmsg;

#[test]
fn official_argument_reordering_is_semantically_equal() {
    let source = parse_args("Value \"%s\" for variable \"%s\".");
    let target = parse_args("変数\"%2$s\"の値\"%1$s\"。");
    assert_eq!(source.args, target.args);
}

#[test]
fn catalog_with_reordered_arguments_passes_validation() {
    let reference = Reference {
        schema: 1,
        product_version: "test".to_string(),
        install_dir: "test".to_string(),
        generated_by: "test".to_string(),
        keys: {
            let mut keys = BTreeMap::new();
            keys.insert(
                "msg.test".to_string(),
                vmlh_core::RefEntry {
                    source: "Value \"%s\" for \"%s\".".to_string(),
                    modules: Default::default(),
                    occurrences: 1,
                },
            );
            keys
        },
        conflicts: Vec::new(),
    };
    let catalog =
        Vmsg::parse("msg.test = \"値|22%2$s|22の変数|22%1$s|22。\"\r\n".as_bytes()).unwrap();
    let report = check_catalog(&catalog, &reference);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
}

#[test]
fn bad_placeholder_is_rejected() {
    let reference = Reference {
        schema: 1,
        product_version: "test".to_string(),
        install_dir: "test".to_string(),
        generated_by: "test".to_string(),
        keys: {
            let mut keys = BTreeMap::new();
            keys.insert(
                "msg.test".to_string(),
                vmlh_core::RefEntry {
                    source: "Value %s".to_string(),
                    modules: Default::default(),
                    occurrences: 1,
                },
            );
            keys
        },
        conflicts: Vec::new(),
    };
    let catalog = Vmsg::parse("msg.test = \"Value %s %s\"\r\n".as_bytes()).unwrap();
    let report = check_catalog(&catalog, &reference);
    assert!(!report.errors.is_empty());
}

#[test]
fn marker_scanning_ignores_invalid_keys() {
    let mut reference = Reference::empty();
    scan_bytes(
        "vmware.exe",
        b"@&!*@*@(msg.good)Good\0@&!*@*@(bad key)Bad\0@&!*@*@(msg.state)State\0",
        &mut reference,
    );
    assert_eq!(reference.keys.len(), 2);
    assert!(reference.keys.contains_key("msg.good"));
    assert!(reference.keys.contains_key("msg.state"));
}
