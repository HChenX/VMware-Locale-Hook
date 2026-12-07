//! Core logic for VMware Locale Hook (VMLH).
//!
//! This crate is intentionally platform independent: parsing of VMware message
//! catalogs (\`.vmsg\`), extraction of inline English defaults from PE files,
//! language-pack composition and validation, and path planning all live here so
//! that the CLI, the launcher and the injected hook DLL share one implementation.

pub mod extract;
pub mod locale;
pub mod pack;
pub mod paths;
pub mod pe;
pub mod validate;
pub mod vmsg;

pub use extract::{extract_reference, RefEntry, Reference};
pub use locale::{normalize_locale, resolve_locale};
pub use pack::{compose, BuildReport, BuildResult, Entry, Manifest, Pack};
pub use paths::{plan_redirect, HookConfig, Redirect};
pub use validate::{check_pack, parse_args, ArgMap, CheckReport, Issue, Severity};
pub use vmsg::{Vmsg, VmsgError};

/// Version of the crate / CLI.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Version of the on-disk JSON schemas produced by this crate.
pub const SCHEMA_VERSION: u32 = 1;
