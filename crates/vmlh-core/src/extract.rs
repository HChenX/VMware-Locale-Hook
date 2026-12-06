//! Extraction of inline English message defaults from VMware binaries.
//!
//! VMware embeds every user-visible message as a marker literal:
//!
//! ```text
//! @&!*@*@(msg.vmui.preferences)Preferences
//! ```
//!
//! The marker doubles as the message key and as the English fallback text.
//! Scanning the installed binaries yields the authoritative list of keys for
//! the *current* product version, which is what the validator and the
//! coverage report are based on.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;

pub const MARKER: &[u8] = b"@&!*@*@(";
const MAX_KEY_LEN: usize = 200;
const MAX_DEFAULT_LEN: usize = 4096;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefEntry {
    /// English default text (without the marker prefix).
    pub source: String,
    /// Modules that reference this key, relative to the installation root.
    pub modules: BTreeSet<String>,
    pub occurrences: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConflictVariant {
    pub source: String,
    pub module: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub key: String,
    pub variants: Vec<ConflictVariant>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reference {
    pub schema: u32,
    pub product_version: String,
    pub install_dir: String,
    pub generated_by: String,
    pub keys: BTreeMap<String, RefEntry>,
    #[serde(default)]
    pub conflicts: Vec<Conflict>,
}

impl Reference {
    pub fn empty() -> Self {
        Self {
            schema: SCHEMA_VERSION,
            product_version: String::new(),
            install_dir: String::new(),
            generated_by: format!("vmlh {}", crate::VERSION),
            keys: BTreeMap::new(),
            conflicts: Vec::new(),
        }
    }
}

/// Scan all `.exe`/`.dll` files below `install_dir` and build a reference.
pub fn extract_reference(
    install_dir: &Path,
    product_version: &str,
) -> Result<Reference, Box<dyn std::error::Error + Send + Sync>> {
    let mut reference = Reference::empty();
    reference.product_version = product_version.to_string();
    reference.install_dir = install_dir.display().to_string();

    let mut files = Vec::new();
    collect_binaries(install_dir, install_dir, &mut files)?;
    files.sort();

    for path in files {
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("warning: cannot read {}: {error}", path.display());
                continue;
            }
        };
        let module = path
            .strip_prefix(install_dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('/', "\\");
        scan_bytes(&module, &bytes, &mut reference);
    }
    Ok(reference)
}

fn collect_binaries(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name == "messages" || name == "tools-upgraders" {
                continue;
            }
            collect_binaries(root, &path, out)?;
        } else if file_type.is_file() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.ends_with(".exe") || name.ends_with(".dll") {
                out.push(path);
            }
        }
    }
    let _ = root;
    Ok(())
}

/// Scan one binary image and update the reference (public for tests).
pub fn scan_bytes(module: &str, bytes: &[u8], reference: &mut Reference) {
    let mut offset = 0usize;
    while let Some(relative) = find_subslice(&bytes[offset..], MARKER) {
        let start = offset + relative;
        let key_start = start + MARKER.len();
        let Some(close_relative) = bytes[key_start..].iter().position(|&byte| byte == b')') else {
            offset = start + 1;
            continue;
        };
        if close_relative == 0 || close_relative > MAX_KEY_LEN {
            offset = start + 1;
            continue;
        }
        let key_bytes = &bytes[key_start..key_start + close_relative];
        if !key_bytes
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
        {
            offset = start + 1;
            continue;
        }
        let key = String::from_utf8_lossy(key_bytes).into_owned();
        let default_start = key_start + close_relative + 1;
        let default_end = bytes[default_start..]
            .iter()
            .position(|&byte| byte == 0)
            .map(|position| default_start + position)
            .unwrap_or(bytes.len());
        if default_end.saturating_sub(default_start) > MAX_DEFAULT_LEN {
            offset = start + 1;
            continue;
        }
        let source = String::from_utf8_lossy(&bytes[default_start..default_end]).into_owned();

        match reference.keys.get_mut(&key) {
            Some(entry) => {
                entry.occurrences += 1;
                entry.modules.insert(module.to_string());
                if entry.source != source {
                    let conflict = reference
                        .conflicts
                        .iter_mut()
                        .find(|conflict| conflict.key == key);
                    let variant = ConflictVariant {
                        source: source.clone(),
                        module: module.to_string(),
                    };
                    match conflict {
                        Some(conflict) => {
                            if !conflict.variants.contains(&variant) {
                                conflict.variants.push(variant);
                            }
                        }
                        None => reference.conflicts.push(Conflict {
                            key: key.clone(),
                            variants: vec![variant],
                        }),
                    }
                }
            }
            None => {
                let mut modules = BTreeSet::new();
                modules.insert(module.to_string());
                reference.keys.insert(
                    key,
                    RefEntry {
                        source,
                        modules,
                        occurrences: 1,
                    },
                );
            }
        }
        offset = default_end.max(start + 1);
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_keys_and_detects_conflicts() {
        let bytes = b"xx@&!*@*@(msg.a)Alpha\0yy@&!*@*@(msg.b)Bravo\0@&!*@*@(msg.a)Alpha\0";
        let mut reference = Reference::empty();
        scan_bytes("vmware.exe", bytes, &mut reference);
        assert_eq!(reference.keys.len(), 2);
        assert_eq!(reference.keys["msg.a"].source, "Alpha");
        assert_eq!(reference.keys["msg.a"].occurrences, 2);
        assert!(reference.conflicts.is_empty());
    }

    #[test]
    fn records_conflicting_defaults() {
        let bytes = b"@&!*@*@(msg.a)One\0@&!*@*@(msg.a)Two\0";
        let mut reference = Reference::empty();
        scan_bytes("vmrun.exe", bytes, &mut reference);
        assert_eq!(reference.conflicts.len(), 1);
        assert_eq!(reference.conflicts[0].variants.len(), 1);
    }
}
