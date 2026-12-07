//! Language pack model, composition and build reporting.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::extract::Reference;
use crate::vmsg::Vmsg;
use crate::SCHEMA_VERSION;

fn default_schema() -> u32 {
    SCHEMA_VERSION
}

fn default_priority() -> i32 {
    100
}

fn default_source_language() -> String {
    "en".to_string()
}

fn default_catalog() -> String {
    "vmware.vmsg".to_string()
}

fn default_status() -> String {
    "translated".to_string()
}

fn default_channel() -> String {
    "catalog".to_string()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Requires {
    #[serde(default)]
    pub product: String,
    #[serde(default)]
    pub min: String,
    #[serde(default)]
    pub max: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub id: String,
    pub locale: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub english_name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub requires: Requires,
    #[serde(default)]
    pub extends: Vec<String>,
    #[serde(default = "default_priority")]
    pub priority: i32,
    #[serde(default = "default_source_language")]
    pub source_language: String,
    #[serde(default = "default_catalog")]
    pub catalog: String,
    #[serde(default)]
    pub resources: BTreeMap<String, String>,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub key: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub module: String,
    #[serde(default = "default_status")]
    pub status: String,
    /// "catalog" (composed into vmware.vmsg) or "ui" (runtime text bridge only).
    #[serde(default = "default_channel")]
    pub channel: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub source_hash: String,
}

#[derive(Clone, Debug)]
pub struct Pack {
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub entries: BTreeMap<String, Entry>,
}

impl Pack {
    /// Load a language pack from a directory.
    ///
    /// Translation data may be supplied as JSONL files in `strings/` (the
    /// authoring format) or as a raw `vmware.vmsg` catalog (interoperability
    /// with existing community packs). JSONL wins when both are present.
    pub fn load(dir: &Path) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let manifest_path = dir.join("pack.json");
        let manifest: Manifest = serde_json::from_slice(&fs::read(&manifest_path)?)?;
        let mut entries: BTreeMap<String, Entry> = BTreeMap::new();

        let strings_dir = dir.join("strings");
        let mut loaded_jsonl = false;
        if strings_dir.is_dir() {
            let mut files: Vec<PathBuf> = fs::read_dir(&strings_dir)?
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
                .collect();
            files.sort();
            for file in files {
                loaded_jsonl |= Self::load_jsonl(&file, &mut entries)?;
            }
        }

        if !loaded_jsonl {
            let catalog_path = dir.join(&manifest.catalog);
            if catalog_path.is_file() {
                let catalog = Vmsg::parse(&fs::read(&catalog_path)?)?;
                for (key, value) in catalog.iter() {
                    entries.insert(
                        key.to_string(),
                        Entry {
                            key: key.to_string(),
                            source: String::new(),
                            target: value.to_string(),
                            module: String::new(),
                            status: "raw".to_string(),
                            channel: "catalog".to_string(),
                            note: String::new(),
                            source_hash: String::new(),
                        },
                    );
                }
            }
        }

        Ok(Pack {
            dir: dir.to_path_buf(),
            manifest,
            entries,
        })
    }

    fn load_jsonl(
        file: &Path,
        entries: &mut BTreeMap<String, Entry>,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let text = fs::read_to_string(file)?;
        let mut any = false;
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            any = true;
            let entry: Entry = serde_json::from_str(trimmed)
                .map_err(|error| format!("{}:{}: {error}", file.display(), index + 1))?;
            if entry.key.is_empty() {
                return Err(format!("{}:{}: empty key", file.display(), index + 1).into());
            }
            if entries.contains_key(&entry.key) {
                return Err(format!(
                    "{}:{}: duplicate key {}",
                    file.display(),
                    index + 1,
                    entry.key
                )
                .into());
            }
            entries.insert(entry.key.clone(), entry);
        }
        Ok(any)
    }

    /// Absolute resource paths for this pack, keyed by resource kind.
    pub fn resolve_resources(&self) -> BTreeMap<String, String> {
        let mut resolved = BTreeMap::new();
        for (kind, relative) in &self.manifest.resources {
            let path = self.dir.join(relative);
            if path.is_file() {
                resolved.insert(kind.clone(), path.display().to_string());
            }
        }
        resolved
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackStats {
    pub id: String,
    pub locale: String,
    pub entries: usize,
    pub applied: usize,
    pub priority: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildReport {
    pub schema: u32,
    pub locale: String,
    pub generated_by: String,
    pub keys: usize,
    pub reference_keys: usize,
    pub translated_reference_keys: usize,
    pub missing_reference_keys: usize,
    pub missing_by_module: BTreeMap<String, usize>,
    pub unknown_keys: usize,
    pub sha256: String,
    pub packs: Vec<PackStats>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct BuildResult {
    pub vmsg: Vmsg,
    pub report: BuildReport,
}

/// Merge packs (in priority order) into a single catalog.
pub fn compose(packs: &[Pack], reference: Option<&Reference>) -> BuildResult {
    let mut order: Vec<usize> = (0..packs.len()).collect();
    order.sort_by_key(|&index| packs[index].manifest.priority);

    let mut catalog = Vmsg::new();
    let mut stats: Vec<PackStats> = Vec::new();
    let mut warnings = Vec::new();

    for &index in &order {
        let pack = &packs[index];
        let mut applied = 0usize;
        for (key, entry) in &pack.entries {
            if entry.channel == "ui" {
                continue;
            }
            if entry.target.is_empty() || entry.status == "rejected" || entry.status == "todo" {
                continue;
            }
            catalog.insert(key.clone(), entry.target.clone());
            applied += 1;
        }
        if applied == 0 && !pack.entries.is_empty() {
            warnings.push(format!(
                "pack {} contributed no translations",
                pack.manifest.id
            ));
        }
        stats.push(PackStats {
            id: pack.manifest.id.clone(),
            locale: pack.manifest.locale.clone(),
            entries: pack.entries.len(),
            applied,
            priority: pack.manifest.priority,
        });
    }

    let locale = packs
        .first()
        .map(|pack| pack.manifest.locale.clone())
        .unwrap_or_default();

    let mut report = BuildReport {
        schema: SCHEMA_VERSION,
        locale,
        generated_by: format!("vmlh {}", crate::VERSION),
        keys: catalog.len(),
        ..BuildReport::default()
    };
    report.packs = stats;
    report.warnings = warnings;

    if let Some(reference) = reference {
        report.reference_keys = reference
            .keys
            .values()
            .filter(|entry| !entry.source.trim().is_empty())
            .count();
        let mut missing_by_module: BTreeMap<String, usize> = BTreeMap::new();
        for (key, entry) in &reference.keys {
            if entry.source.trim().is_empty() {
                continue;
            }
            if catalog.contains_key(key) {
                report.translated_reference_keys += 1;
            } else {
                for module in &entry.modules {
                    *missing_by_module.entry(module.clone()).or_insert(0) += 1;
                }
            }
        }
        report.missing_reference_keys = report
            .reference_keys
            .saturating_sub(report.translated_reference_keys);
        report.missing_by_module = missing_by_module;
        report.unknown_keys = catalog
            .keys()
            .filter(|key| !reference.keys.contains_key(*key))
            .count();
    }

    let bytes = catalog.to_bytes();
    let digest = Sha256::digest(&bytes);
    report.sha256 = format!("{digest:x}");

    BuildResult {
        vmsg: catalog,
        report,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, target: &str) -> Entry {
        Entry {
            key: key.to_string(),
            source: String::new(),
            target: target.to_string(),
            module: String::new(),
            status: "translated".to_string(),
            channel: "catalog".to_string(),
            note: String::new(),
            source_hash: String::new(),
        }
    }

    #[test]
    fn later_packs_override_earlier_ones() {
        let mut base_entries = BTreeMap::new();
        base_entries.insert("a".to_string(), entry("a", "base"));
        base_entries.insert("b".to_string(), entry("b", "base"));
        let base = Pack {
            dir: PathBuf::from("."),
            manifest: Manifest {
                id: "base".to_string(),
                locale: "zh_CN".to_string(),
                priority: 10,
                ..serde_json::from_str("{\"id\":\"base\",\"locale\":\"zh_CN\"}").unwrap()
            },
            entries: base_entries,
        };
        let mut overlay_entries = BTreeMap::new();
        overlay_entries.insert("a".to_string(), entry("a", "overlay"));
        let overlay = Pack {
            dir: PathBuf::from("."),
            manifest: Manifest {
                id: "overlay".to_string(),
                locale: "zh_CN".to_string(),
                priority: 20,
                ..serde_json::from_str("{\"id\":\"overlay\",\"locale\":\"zh_CN\"}").unwrap()
            },
            entries: overlay_entries,
        };
        let result = compose(&[overlay, base], None);
        assert_eq!(result.vmsg.get("a"), Some("overlay"));
        assert_eq!(result.vmsg.get("b"), Some("base"));
    }
}