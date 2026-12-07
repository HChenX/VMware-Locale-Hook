//! Path planning shared by the launcher, the hook DLL and unit tests.
//!
//! VMware resolves localized resources as
//! `<install>\messages\<locale>\<file>`. The hook maps those requests onto the
//! active language pack without touching the installation directory. Keeping
//! the decision logic here makes it testable without injecting into a real
//! process.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookConfig {
    /// Locale requested from VMware (for example `zh_CN`).
    pub locale: String,
    /// Absolute path of the merged `.vmsg` catalog.
    pub catalog: String,
    /// Absolute VMware installation directory. Child-process injection only
    /// targets executables below this directory.
    #[serde(default)]
    pub install_dir: String,
    /// When true any `.vmsg` request is mapped to `catalog`, regardless of the
    /// locale directory VMware asked for.
    #[serde(default = "default_true")]
    pub force_catalog: bool,
    /// Resource kind (`vmui` / `vmappsdk`) -> absolute DLL path.
    #[serde(default)]
    pub resources: BTreeMap<String, String>,
}

impl Default for HookConfig {
    fn default() -> Self {
        Self {
            locale: String::new(),
            catalog: String::new(),
            install_dir: String::new(),
            force_catalog: true,
            resources: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Redirect {
    /// The requested message catalog should be replaced by `HookConfig::catalog`.
    Catalog,
    /// The requested language resource DLL should be replaced by the pack
    /// resource of the given kind (`vmui` or `vmappsdk`).
    Resource(String),
}

const MESSAGES_MARKER: &[u8] = b"\\messages\\";
const RELATIVE_MARKER: &[u8] = b"messages\\";

/// Byte-wise case-insensitive helpers.
///
/// The hook calls this module for every file open in the target process, so the
/// implementation works on bytes and never allocates a lowercased copy of the
/// path.
fn rfind_ignore_case(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .rposition(|window| window.eq_ignore_ascii_case(needle))
}

fn starts_with_ignore_case(haystack: &[u8], prefix: &[u8]) -> bool {
    haystack
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn ends_with_ignore_case(haystack: &[u8], suffix: &[u8]) -> bool {
    haystack
        .len()
        .checked_sub(suffix.len())
        .map(|start| haystack[start..].eq_ignore_ascii_case(suffix))
        .unwrap_or(false)
}

/// Split `...\messages\<locale>\<file>` into its locale and file name.
///
/// A leading `messages\` (relative form) is accepted as well. Both returned
/// slices are borrowed from `request`; splitting on a backslash byte is safe
/// because that byte never occurs inside a multi-byte UTF-8 sequence.
fn split_locale_request(request: &str) -> Option<(&str, &str)> {
    let bytes = request.as_bytes();
    let offset = match rfind_ignore_case(bytes, MESSAGES_MARKER) {
        Some(index) => index + MESSAGES_MARKER.len(),
        None if starts_with_ignore_case(bytes, RELATIVE_MARKER) => RELATIVE_MARKER.len(),
        None => return None,
    };
    let rest = &bytes[offset..];
    let split = rest.iter().position(|&byte| byte == b'\\')?;
    let tag = std::str::from_utf8(&rest[..split]).ok()?;
    let file = std::str::from_utf8(&rest[split + 1..]).ok()?;
    Some((tag, file))
}

/// Decide whether a requested file path should be redirected.
///
/// The match is suffix based: `...\messages\<locale>\vmware.vmsg`. This is
/// independent of the installation root (including processes running from the
/// `x64` subdirectory) and tolerates the `\\?\` prefix used by long-path aware
/// code.
pub fn plan_redirect(request: &str, config: &HookConfig) -> Option<Redirect> {
    let (tag, file) = split_locale_request(request)?;
    if !is_valid_locale_segment(tag) || file.is_empty() || file.contains('\\') {
        return None;
    }

    if ends_with_ignore_case(file.as_bytes(), b".vmsg") {
        if !config.force_catalog && !tag.eq_ignore_ascii_case(&config.locale) {
            return None;
        }
        return (!config.catalog.is_empty()).then_some(Redirect::Catalog);
    }

    // Only the two resource DLLs VMware loads from a locale directory are
    // redirected, and only when the configuration actually provides them.
    let tag_lower = tag.to_ascii_lowercase();
    for kind in ["vmui", "vmappsdk"] {
        if file.eq_ignore_ascii_case(&format!("{kind}-{tag_lower}.dll")) {
            return config
                .resources
                .get(kind)
                .is_some_and(|path| !path.is_empty())
                .then(|| Redirect::Resource(kind.to_string()));
        }
    }
    None
}

/// A locale segment must be safe to use as a single path component.
pub fn is_valid_locale_segment(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 32
        && tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> HookConfig {
        HookConfig {
            locale: "zh_CN".to_string(),
            catalog: "C:\\cache\\zh_CN.vmsg".to_string(),
            install_dir: "C:\\fixtures\\vmware".to_string(),
            force_catalog: true,
            resources: BTreeMap::new(),
        }
    }

    #[test]
    fn maps_catalog_requests() {
        let request = "C:\\fixtures\\vmware\\messages\\zh_CN\\vmware.vmsg";
        assert_eq!(plan_redirect(request, &config()), Some(Redirect::Catalog));
        let long = "\\\\?\\C:\\fixtures\\vmware\\messages\\ja\\vmware.vmsg";
        assert_eq!(plan_redirect(long, &config()), Some(Redirect::Catalog));
        assert_eq!(
            plan_redirect("messages\\zh_CN\\vmware.vmsg", &config()),
            Some(Redirect::Catalog)
        );
    }

    #[test]
    fn ignores_non_catalog_paths() {
        let cfg = config();
        assert_eq!(
            plan_redirect("C:\\Windows\\System32\\kernel32.dll", &cfg),
            None
        );
        assert_eq!(
            plan_redirect("C:\\fixtures\\messages\\zh_CN\\vmware.vmsg.bak", &cfg),
            None
        );
        assert_eq!(
            plan_redirect("C:\\messages\\..\\evil\\vmware.vmsg", &cfg),
            None
        );
        assert_eq!(
            plan_redirect("C:\\fixtures\\messages\\zh_CN\\sub\\vmware.vmsg", &cfg),
            None
        );
    }

    #[test]
    fn maps_any_catalog_name_inside_locale_directory() {
        let request = "C:\\fixtures\\vmware\\messages\\zh_CN\\(null).vmsg";
        assert_eq!(plan_redirect(request, &config()), Some(Redirect::Catalog));
        let request = "C:\\fixtures\\vmware\\messages\\zh_CN\\vmnetcfg.vmsg";
        assert_eq!(plan_redirect(request, &config()), Some(Redirect::Catalog));
    }

    #[test]
    fn honours_locale_and_catalog_configuration() {
        let mut cfg = config();
        cfg.force_catalog = false;
        assert_eq!(
            plan_redirect("C:\\m\\messages\\zh_CN\\vmware.vmsg", &cfg),
            Some(Redirect::Catalog)
        );
        assert_eq!(
            plan_redirect("C:\\m\\messages\\ja\\vmware.vmsg", &cfg),
            None
        );
        cfg.force_catalog = true;
        cfg.catalog.clear();
        assert_eq!(
            plan_redirect("C:\\m\\messages\\ja\\vmware.vmsg", &cfg),
            None
        );
    }

    #[test]
    fn maps_only_present_resources() {
        let request = "C:\\fixtures\\vmware\\messages\\zh_CN\\vmui-zh_CN.dll";
        assert_eq!(plan_redirect(request, &config()), None);
        let mut cfg = config();
        cfg.resources.insert(
            "vmui".to_string(),
            "C:\\fixtures\\packs\\zh_CN\\vmui-zh_CN.dll".to_string(),
        );
        assert_eq!(
            plan_redirect(request, &cfg),
            Some(Redirect::Resource("vmui".to_string()))
        );
        assert_eq!(
            plan_redirect(
                "C:\\fixtures\\vmware\\messages\\zh_CN\\vmappsdk-zh_CN.dll",
                &cfg
            ),
            None
        );
    }
}
