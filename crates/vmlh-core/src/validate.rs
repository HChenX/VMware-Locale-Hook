//! Validation of message catalogs against an extracted English reference.
//!
//! VMware formats messages with printf-style specifiers. Translations are
//! allowed to reorder arguments with positional specifiers (`%2$s`), but the
//! set of referenced arguments and their conversion types must stay
//! identical. This module implements that semantic check.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::extract::Reference;
use crate::pack::Pack;
use crate::vmsg::Vmsg;

/// The argument map of a format string: argument index -> `length+conversion`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArgMap {
    pub args: BTreeMap<usize, String>,
    /// Non-fatal parser notes (for example a literal percent sign that is not
    /// followed by a valid conversion).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Set when a `%n` conversion was found (never valid in a translation).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_percent_n: bool,
}

const CONVERSIONS: &str = "diouxXeEfFgGaAcCsSpn";
const LENGTHS: [&str; 13] = [
    "I64", "I32", "ll", "hh", "h", "l", "L", "q", "j", "z", "t", "w", "",
];

/// Parse printf-style specifiers into a semantic argument map.
pub fn parse_args(text: &str) -> ArgMap {
    let bytes = text.as_bytes();
    let mut result = ArgMap::default();
    let mut index = 0usize;
    let mut next_positional = 1usize;

    while index < bytes.len() {
        if bytes[index] != b'%' {
            index += 1;
            continue;
        }
        if index + 1 < bytes.len() && bytes[index + 1] == b'%' {
            index += 2;
            continue;
        }

        let start = index;
        index += 1;

        // Optional positional prefix: `%1$`.
        let digits_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        let mut position: Option<usize> = None;
        if index > digits_start && index < bytes.len() && bytes[index] == b'$' {
            let parsed = text[digits_start..index].parse::<usize>().ok();
            if let Some(value) = parsed {
                if value > 0 {
                    position = Some(value);
                }
            }
            index += 1;
        } else {
            index = digits_start;
        }

        // Flags.
        while index < bytes.len()
            && matches!(bytes[index], b'-' | b'+' | b' ' | b'#' | b'0' | b'\'')
        {
            index += 1;
        }
        // Width.
        if index < bytes.len() && bytes[index] == b'*' {
            index += 1;
        } else {
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
        }
        // Precision.
        if index < bytes.len() && bytes[index] == b'.' {
            index += 1;
            if index < bytes.len() && bytes[index] == b'*' {
                index += 1;
            } else {
                while index < bytes.len() && bytes[index].is_ascii_digit() {
                    index += 1;
                }
            }
        }
        // Length modifier.
        let mut length = "";
        for candidate in LENGTHS {
            if candidate.is_empty() {
                break;
            }
            if text[index..].starts_with(candidate) {
                length = candidate;
                index += candidate.len();
                break;
            }
        }
        if index >= bytes.len() {
            result
                .warnings
                .push(format!("unterminated format specifier at byte {start}"));
            break;
        }
        let conversion = bytes[index] as char;
        if !CONVERSIONS.contains(conversion) {
            result.warnings.push(format!(
                "literal % not followed by a conversion at byte {start}"
            ));
            index = start + 1;
            continue;
        }

        let argument_index = position.unwrap_or_else(|| {
            let current = next_positional;
            next_positional += 1;
            current
        });
        if conversion == 'n' {
            result.has_percent_n = true;
        }
        let ty = format!("{length}{conversion}");
        if let Some(previous) = result.args.insert(argument_index, ty.clone()) {
            result.warnings.push(format!(
                "argument %{argument_index} has conflicting types ({previous} and {ty})"
            ));
        }
        index += 1;
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub severity: Severity,
    pub key: String,
    #[serde(default)]
    pub module: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckStats {
    pub entries: usize,
    pub translated: usize,
    pub reference_keys: usize,
    pub covered_reference_keys: usize,
    pub missing_reference_keys: usize,
    pub unknown_keys: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
    pub stats: CheckStats,
}

/// Validate a language pack against the English reference of the installed
/// product.
pub fn check_pack(pack: &Pack, reference: &Reference) -> CheckReport {
    let mut report = CheckReport::default();
    report.stats.entries = pack.entries.len();
    report.stats.reference_keys = reference.keys.len();
    let mut covered = 0usize;

    for (key, entry) in &pack.entries {
        if entry.channel == "ui" {
            continue;
        }
        if entry.status == "machine"
            || entry
                .note
                .to_ascii_lowercase()
                .contains("machine translation")
        {
            report.errors.push(Issue {
                severity: Severity::Error,
                key: key.clone(),
                module: entry.module.clone(),
                message: "machine translations are not allowed in a release pack".to_string(),
            });
        }
        if entry.target.trim().is_empty() {
            if entry.status != "todo" && entry.status != "rejected" {
                report.warnings.push(Issue {
                    severity: Severity::Warning,
                    key: key.clone(),
                    module: entry.module.clone(),
                    message: "entry has an empty translation".to_string(),
                });
            }
            continue;
        }
        report.stats.translated += 1;

        let Some(reference_entry) = reference.keys.get(key) else {
            report.stats.unknown_keys += 1;
            report.warnings.push(Issue {
                severity: Severity::Warning,
                key: key.clone(),
                module: entry.module.clone(),
                message: "key is not referenced by the installed product".to_string(),
            });
            continue;
        };
        covered += 1;

        if !entry.source.is_empty() && entry.source != reference_entry.source {
            report.warnings.push(Issue {
                severity: Severity::Warning,
                key: key.clone(),
                module: entry.module.clone(),
                message: format!(
                    "source text differs from the installed product; re-translation may be required (was {:?}, now {:?})",
                    entry.source, reference_entry.source
                ),
            });
        }

        let source_args = parse_args(&reference_entry.source);
        let target_args = parse_args(&entry.target);
        if target_args.has_percent_n {
            report.errors.push(Issue {
                severity: Severity::Error,
                key: key.clone(),
                module: entry.module.clone(),
                message: "translation contains %n, which is not allowed".to_string(),
            });
        }
        if source_args.args != target_args.args {
            report.errors.push(Issue {
                severity: Severity::Error,
                key: key.clone(),
                module: entry.module.clone(),
                message: format!(
                    "format arguments do not match: source has {:?}, translation has {:?}",
                    source_args.args, target_args.args
                ),
            });
        }
    }

    report.stats.covered_reference_keys = covered;
    report.stats.missing_reference_keys = reference
        .keys
        .iter()
        .filter(|(key, entry)| !entry.source.trim().is_empty() && !pack.entries.contains_key(*key))
        .count();
    report
}

/// Compare an existing catalog (for example an official `ja` catalog) with
/// the English reference. Used by `self-test` and by legacy pack import.
pub fn check_catalog(catalog: &Vmsg, reference: &Reference) -> CheckReport {
    let mut report = CheckReport::default();
    report.stats.reference_keys = reference.keys.len();
    report.stats.entries = catalog.len();
    for (key, value) in catalog.iter() {
        let Some(reference_entry) = reference.keys.get(key) else {
            continue;
        };
        report.stats.covered_reference_keys += 1;
        let source_args = parse_args(&reference_entry.source);
        let target_args = parse_args(value);
        if target_args.has_percent_n {
            report.errors.push(Issue {
                severity: Severity::Error,
                key: key.to_string(),
                module: reference_entry.modules.first().cloned().unwrap_or_default(),
                message: "catalog value contains %n".to_string(),
            });
        }
        if source_args.args != target_args.args {
            report.errors.push(Issue {
                severity: Severity::Error,
                key: key.to_string(),
                module: reference_entry.modules.first().cloned().unwrap_or_default(),
                message: format!(
                    "argument map mismatch: source {:?}, catalog {:?}",
                    source_args.args, target_args.args
                ),
            });
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positional_reordering_is_equivalent() {
        let source = parse_args("Value \"%s\" for variable \"%s\".");
        let target = parse_args("変数\"%2$s\"の値\"%1$s\"。");
        assert_eq!(source.args, target.args);
    }

    #[test]
    fn mixed_positional_and_sequential() {
        let source = parse_args("a %s b %d c %I64d");
        assert_eq!(source.args.get(&1).map(String::as_str), Some("s"));
        assert_eq!(source.args.get(&2).map(String::as_str), Some("d"));
        assert_eq!(source.args.get(&3).map(String::as_str), Some("I64d"));
    }

    #[test]
    fn literal_percent_and_percent_s() {
        let map = parse_args("Packet Loss (%): %S %05u");
        assert!(!map.warnings.is_empty());
        assert_eq!(map.args.get(&1).map(String::as_str), Some("S"));
        assert_eq!(map.args.get(&2).map(String::as_str), Some("u"));
    }

    #[test]
    fn percent_n_is_flagged() {
        assert!(parse_args("x %n y").has_percent_n);
    }
}
