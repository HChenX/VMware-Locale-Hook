//! Locale tag normalization and resolution.
//!
//! VMware stores language catalogs in directories named after the locale,
//! for example `zh_CN` or `ja`. The tool accepts common BCP-47 spellings
//! (such as `zh-CN`) and normalizes them to that directory-friendly form.

/// Normalize a locale identifier to VMware directory style.
///
/// Examples: `zh-CN -> zh_CN`, `zh_Hans -> zh_HANS`, `EN -> en`.
pub fn normalize_locale(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    let unified = trimmed.replace('-', "_");
    let mut parts = unified.split('_');
    let language = parts.next()?;
    if !(language.len() == 2 || language.len() == 3)
        || !language.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return None;
    }
    let mut out = language.to_ascii_lowercase();
    for part in parts {
        if part.is_empty() || part.len() > 8 || !part.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        out.push('_');
        out.push_str(&part.to_ascii_uppercase());
    }
    Some(out)
}

/// Resolve a requested locale against the set of available pack locales.
///
/// Exact matches win (case-insensitively); otherwise the base language is
/// matched (`zh` matches `zh_CN`). Returns the canonical locale from
/// `available` so the caller can use it as a path segment.
pub fn resolve_locale(requested: Option<&str>, available: &[String]) -> Option<String> {
    let requested = requested.and_then(normalize_locale)?;
    if let Some(exact) = available
        .iter()
        .find(|candidate| candidate.eq_ignore_ascii_case(&requested))
    {
        return Some(exact.clone());
    }
    let base = requested.split('_').next().unwrap_or(&requested);
    available
        .iter()
        .find(|candidate| {
            candidate
                .split('_')
                .next()
                .is_some_and(|candidate_base| candidate_base.eq_ignore_ascii_case(base))
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_common_tags() {
        assert_eq!(normalize_locale("zh-CN").as_deref(), Some("zh_CN"));
        assert_eq!(normalize_locale(" ZH_cn ").as_deref(), Some("zh_CN"));
        assert_eq!(normalize_locale("ja").as_deref(), Some("ja"));
        assert_eq!(normalize_locale("../evil"), None);
        assert_eq!(normalize_locale("zh_CN x"), None);
    }

    #[test]
    fn resolves_exact_then_base_language() {
        let available = vec!["zh_CN".to_string(), "ja".to_string()];
        assert_eq!(
            resolve_locale(Some("zh-CN"), &available).as_deref(),
            Some("zh_CN")
        );
        assert_eq!(
            resolve_locale(Some("zh_TW"), &available).as_deref(),
            Some("zh_CN")
        );
        assert_eq!(
            resolve_locale(Some("ja"), &available).as_deref(),
            Some("ja")
        );
        assert_eq!(resolve_locale(Some("fr"), &available), None);
    }
}
