//! Path planning shared by the launcher, the hook DLL and unit tests.
//!
//! VMware resolves localized resources as `<install>`messages`<locale>`<file>`.
//! The hook maps those requests onto the active language pack without touching
//! the installation directory. Keeping the decision logic here makes it
//! testable without injecting into a real process.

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
    /// Directory containing the active language pack (used for resources).
    #[serde(default)]
    pub pack_dir: String,
    /// When true any `vmware.vmsg` request is mapped to `catalog`, regardless
    /// of the locale directory VMware asked for.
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
            pack_dir: String::new(),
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

/// Decide whether a requested file path should be redirected.
///
/// The match is suffix based: `...`messages`<locale>`vmware.vmsg`. This is
/// independent of the installation root (including processes running from the
/// `x64` subdirectory) and tolerates the ``??`` prefix used by long-path
/// aware code.
pub fn plan_redirect(request: &str, config: &HookConfig) -> Option<Redirect> {
    let lower = request.to_ascii_lowercase();
    let marker = "\\messages\\";
    let relative_marker = "messages\\";
    let rest = if let Some(marker_index) = lower.rfind(marker) {
        &request[marker_index + marker.len()..]
    } else if lower.starts_with(relative_marker) {
        &request[relative_marker.len()..]
    } else {
        return None;
    };
    let (tag, file) = rest.split_once('\\')?;
    if !is_valid_locale_segment(tag) || file.is_empty() || file.contains('\\') {
        return None;
    }

    let file_lower = file.to_ascii_lowercase();
    if file_lower.ends_with(".vmsg") {
        if config.force_catalog || tag.eq_ignore_ascii_case(&config.locale) {
            if config.catalog.is_empty() {
                return None;
            }
            return Some(Redirect::Catalog);
        }
        return None;
    }

    let tag_lower = tag.to_ascii_lowercase();
    for kind in ["vmui", "vmappsdk"] {
        if file_lower == format!("{kind}-{tag_lower}.dll") {
            let available = config
                .resources
                .get(kind)
                .is_some_and(|path| !path.is_empty());
            if available {
                return Some(Redirect::Resource(kind.to_string()));
            }
            return None;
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
            pack_dir: "C:\\fixtures\\packs\\zh_CN".to_string(),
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
    }

    #[test]
    fn maps_any_catalog_name_inside_locale_directory() {
        let request = "C:\\fixtures\\vmware\\messages\\zh_CN\\(null).vmsg";
        assert_eq!(plan_redirect(request, &config()), Some(Redirect::Catalog));
        let request = "C:\\fixtures\\vmware\\messages\\zh_CN\\vmnetcfg.vmsg";
        assert_eq!(plan_redirect(request, &config()), Some(Redirect::Catalog));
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
    }
}