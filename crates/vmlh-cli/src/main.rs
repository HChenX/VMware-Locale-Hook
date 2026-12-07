use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};

use vmlh_core::pack::{compose, Entry, Manifest, Pack};
use vmlh_core::validate::{check_catalog, check_pack, Issue, Severity};
use vmlh_core::vmsg::Vmsg;
use vmlh_core::{extract_reference, normalize_locale, Reference};

#[derive(Parser)]
#[command(
    name = "vmlh",
    version,
    about = "VMware Workstation locale hook toolkit"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan installed binaries and write an English reference snapshot.
    Extract(ExtractArgs),
    /// Validate language packs against a reference snapshot.
    Check(CheckArgs),
    /// Merge packs into a single VMware message catalog.
    Build(BuildArgs),
    /// Manage language packs.
    Packs {
        #[command(subcommand)]
        command: PacksCommand,
    },
    /// Parse official catalogs and compare them with the English reference.
    #[command(name = "self-test")]
    SelfTest(SelfTestArgs),
    /// Print environment and configuration diagnostics.
    Doctor,
    /// Launch VMware Workstation through the hook launcher.
    Run(RunArgs),
}

#[derive(clap::Args)]
struct ExtractArgs {
    #[arg(long)]
    install_dir: Option<PathBuf>,
    #[arg(long)]
    out: Option<PathBuf>,
    #[arg(long)]
    product_version: Option<String>,
}

#[derive(clap::Args)]
struct CheckArgs {
    #[arg(long)]
    locale: Option<String>,
    #[arg(long = "pack")]
    pack: Vec<PathBuf>,
    #[arg(long)]
    reference: Option<PathBuf>,
    /// Exit with a non-zero status when warnings are present as well as errors.
    #[arg(long)]
    strict: bool,
    /// Fail when any non-empty reference key is not translated.
    #[arg(long)]
    require_coverage: bool,
    #[arg(long)]
    json: bool,
}

#[derive(clap::Args)]
struct BuildArgs {
    #[arg(long)]
    locale: Option<String>,
    #[arg(long = "pack")]
    pack: Vec<PathBuf>,
    #[arg(long)]
    reference: Option<PathBuf>,
    #[arg(long)]
    out: PathBuf,
    #[arg(long)]
    report: Option<PathBuf>,
    #[arg(long)]
    strict: bool,
}

#[derive(clap::Args)]
struct SelfTestArgs {
    #[arg(long)]
    install_dir: Option<PathBuf>,
    #[arg(long)]
    reference: Option<PathBuf>,
}

#[derive(clap::Args)]
struct RunArgs {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,
}

#[derive(Subcommand)]
enum PacksCommand {
    /// List packs found in the pack directory.
    List {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Create a new pack skeleton from a reference snapshot.
    Init {
        locale: String,
        #[arg(long)]
        reference: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        force: bool,
    },
    /// Import a legacy raw vmware.vmsg pack.
    Import {
        #[arg(long)]
        legacy: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        locale: Option<String>,
        #[arg(long)]
        force: bool,
    },
}

fn main() {
    if let Err(error) = run() {
        eprintln!("vmlh: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Extract(args) => extract(args),
        Command::Check(args) => check(args),
        Command::Build(args) => build(args),
        Command::Packs { command } => packs(command),
        Command::SelfTest(args) => self_test(args),
        Command::Doctor => doctor(),
        Command::Run(args) => run_launcher(args),
    }
}

fn extract(args: ExtractArgs) -> Result<()> {
    let install_dir = args
        .install_dir
        .or_else(vmlh_launcher::detect_install_dir)
        .context("cannot locate VMware Workstation; pass --install-dir")?;
    let product_version = args
        .product_version
        .unwrap_or_else(vmlh_launcher::product_version);
    println!(
        "scanning {} (product version {product_version})",
        install_dir.display()
    );
    let reference = extract_reference(&install_dir, &product_version)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    println!(
        "keys: {}  conflicts: {}  modules: {}",
        reference.keys.len(),
        reference.conflicts.len(),
        reference
            .keys
            .values()
            .flat_map(|entry| entry.modules.iter())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    for conflict in &reference.conflicts {
        eprintln!(
            "warning: conflicting defaults for {}: {:?}",
            conflict.key, conflict.variants
        );
    }
    let out = args.out.unwrap_or_else(default_reference_path);
    write_json(&out, &reference)?;
    println!("wrote {}", out.display());
    Ok(())
}

fn check(args: CheckArgs) -> Result<()> {
    let packs = resolve_packs(&args.pack, args.locale.as_deref())?;
    let reference = load_reference(args.reference.as_deref())?;
    let mut all_errors = 0usize;
    let mut all_warnings = 0usize;
    let mut all_missing = 0usize;
    for pack in &packs {
        let report = check_pack(pack, &reference);
        all_errors += report.errors.len();
        all_warnings += report.warnings.len();
        all_missing += report.stats.missing_reference_keys;
        if args.json {
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            println!(
                "pack {} ({}): {} entries, {} translated, {} reference keys covered, {} missing, {} unknown",
                pack.manifest.id,
                pack.manifest.locale,
                report.stats.entries,
                report.stats.translated,
                report.stats.covered_reference_keys,
                report.stats.missing_reference_keys,
                report.stats.unknown_keys
            );
            print_issues(&report.errors);
            print_issues(&report.warnings);
        }
    }
    if all_errors > 0 || (args.strict && all_warnings > 0) {
        bail!("check failed: {all_errors} errors, {all_warnings} warnings");
    }
    if args.require_coverage && all_missing > 0 {
        bail!("check failed: {all_missing} reference keys are not translated");
    }
    Ok(())
}

fn build(args: BuildArgs) -> Result<()> {
    let packs = resolve_packs(&args.pack, args.locale.as_deref())?;
    let reference = args
        .reference
        .as_deref()
        .map(load_reference_at)
        .transpose()?;

    if let Some(reference) = &reference {
        for pack in &packs {
            let report = check_pack(pack, reference);
            if !report.errors.is_empty() {
                print_issues(&report.errors);
                bail!("pack {} has validation errors", pack.manifest.id);
            }
        }
    }

    let result = compose(&packs, reference.as_ref());
    if args.strict && result.report.keys == 0 {
        bail!("refusing to write an empty catalog");
    }
    if let Some(parent) = args.out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(&args.out, result.vmsg.to_bytes())?;
    let report_path = args
        .report
        .unwrap_or_else(|| args.out.with_extension("report.json"));
    write_json(&report_path, &result.report)?;
    println!(
        "built {} keys for {} ({} reference keys covered, {} missing, {} unknown) -> {}",
        result.report.keys,
        result.report.locale,
        result.report.translated_reference_keys,
        result.report.missing_reference_keys,
        result.report.unknown_keys,
        args.out.display()
    );
    Ok(())
}

fn packs(command: PacksCommand) -> Result<()> {
    match command {
        PacksCommand::List { dir } => {
            let root = dir.unwrap_or_else(default_pack_root);
            if !root.is_dir() {
                bail!("pack directory {} does not exist", root.display());
            }
            let mut found = 0usize;
            for entry in fs::read_dir(&root)? {
                let path = entry?.path();
                if !path.join("pack.json").is_file() {
                    continue;
                }
                match Pack::load(&path) {
                    Ok(pack) => {
                        found += 1;
                        println!(
                            "{}  locale={}  entries={}  version={}  dir={}",
                            pack.manifest.id,
                            pack.manifest.locale,
                            pack.entries.len(),
                            pack.manifest.version,
                            path.display()
                        );
                    }
                    Err(error) => eprintln!("warning: {}: {error}", path.display()),
                }
            }
            if found == 0 {
                println!("no packs found in {}", root.display());
            }
            Ok(())
        }
        PacksCommand::Init {
            locale,
            reference,
            out,
            force,
        } => {
            let locale = normalize_locale(&locale).context("invalid locale")?;
            if out.exists() && !force {
                bail!("{} already exists (use --force)", out.display());
            }
            let reference = load_reference_at(&reference)?;
            fs::create_dir_all(out.join("strings"))?;
            let manifest = Manifest {
                schema: vmlh_core::SCHEMA_VERSION,
                id: locale.clone(),
                locale: locale.clone(),
                aliases: Vec::new(),
                display_name: String::new(),
                english_name: String::new(),
                version: "0.1.0".to_string(),
                requires: Default::default(),
                extends: Vec::new(),
                priority: 100,
                source_language: "en".to_string(),
                catalog: "vmware.vmsg".to_string(),
                resources: Default::default(),
                license: String::new(),
                authors: Vec::new(),
                notes: "generated by vmlh packs init".to_string(),
            };
            write_json(&out.join("pack.json"), &manifest)?;
            let mut lines = String::new();
            for (key, reference_entry) in &reference.keys {
                let entry = Entry {
                    key: key.clone(),
                    source: reference_entry.source.clone(),
                    target: String::new(),
                    module: reference_entry
                        .modules
                        .iter()
                        .next()
                        .cloned()
                        .unwrap_or_default(),
                    status: "todo".to_string(),
                    channel: "catalog".to_string(),
                    note: String::new(),
                    source_hash: String::new(),
                };
                lines.push_str(&serde_json::to_string(&entry)?);
                lines.push('\n');
            }
            fs::write(out.join("strings").join("main.jsonl"), lines)?;
            println!("created pack {} ({} entries)", locale, reference.keys.len());
            Ok(())
        }
        PacksCommand::Import {
            legacy,
            out,
            id,
            locale,
            force,
        } => {
            let catalog_path = legacy.join("vmware.vmsg");
            if !catalog_path.is_file() {
                bail!("{} does not contain vmware.vmsg", legacy.display());
            }
            if out.exists() && !force {
                bail!("{} already exists (use --force)", out.display());
            }
            let catalog = Vmsg::parse(&fs::read(&catalog_path)?)?;
            let locale =
                normalize_locale(locale.as_deref().unwrap_or("zh_CN")).context("invalid locale")?;
            let id = id.unwrap_or_else(|| locale.clone());
            fs::create_dir_all(out.join("strings"))?;
            let manifest = Manifest {
                schema: vmlh_core::SCHEMA_VERSION,
                id: id.clone(),
                locale,
                aliases: Vec::new(),
                display_name: String::new(),
                english_name: String::new(),
                version: "0.1.0".to_string(),
                requires: Default::default(),
                extends: Vec::new(),
                priority: 100,
                source_language: "en".to_string(),
                catalog: "vmware.vmsg".to_string(),
                resources: Default::default(),
                license: String::new(),
                authors: Vec::new(),
                notes: "imported legacy catalog".to_string(),
            };
            write_json(&out.join("pack.json"), &manifest)?;
            let mut lines = String::new();
            for (key, value) in catalog.iter() {
                let entry = Entry {
                    key: key.to_string(),
                    source: String::new(),
                    target: value.to_string(),
                    module: String::new(),
                    status: "imported-legacy".to_string(),
                    channel: "catalog".to_string(),
                    note: String::new(),
                    source_hash: String::new(),
                };
                lines.push_str(&serde_json::to_string(&entry)?);
                lines.push('\n');
            }
            fs::write(out.join("strings").join("imported.jsonl"), lines)?;
            println!("imported {} entries into {}", catalog.len(), out.display());
            Ok(())
        }
    }
}

fn self_test(args: SelfTestArgs) -> Result<()> {
    let install_dir = args
        .install_dir
        .or_else(vmlh_launcher::detect_install_dir)
        .context("cannot locate VMware Workstation; pass --install-dir")?;
    let reference = match args.reference {
        Some(path) => load_reference_at(&path)?,
        None => {
            let version = vmlh_launcher::product_version();
            extract_reference(&install_dir, &version)
                .map_err(|error| anyhow::anyhow!(error.to_string()))?
        }
    };
    let messages = install_dir.join("messages");
    let mut languages = 0usize;
    for entry in
        fs::read_dir(&messages).with_context(|| format!("cannot list {}", messages.display()))?
    {
        let path = entry?.path();
        let catalog_path = path.join("vmware.vmsg");
        if !catalog_path.is_file() {
            continue;
        }
        languages += 1;
        let catalog = Vmsg::parse(&fs::read(&catalog_path)?)?;
        let report = check_catalog(&catalog, &reference);
        println!(
            "{}: {} entries, {} compared, {} errors",
            path.file_name().unwrap_or_default().to_string_lossy(),
            catalog.len(),
            report.stats.covered_reference_keys,
            report.errors.len()
        );
        print_issues(&report.errors);
    }
    if languages == 0 {
        bail!("no official catalogs found under {}", messages.display());
    }
    Ok(())
}

fn doctor() -> Result<()> {
    println!("vmlh {}", vmlh_core::VERSION);
    match vmlh_launcher::detect_install_dir() {
        Some(dir) => {
            println!("install dir: {}", dir.display());
            let messages = dir.join("messages");
            println!(
                "messages dir: {} (exists={})",
                messages.display(),
                messages.is_dir()
            );
            if let Ok(entries) = fs::read_dir(&messages) {
                let locales: Vec<String> = entries
                    .filter_map(|entry| entry.ok())
                    .filter(|entry| entry.path().is_dir())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect();
                println!("installed locales: {}", locales.join(", "));
            }
            let bitness = vmlh_launcher::vmware_bitness(&dir);
            match bitness {
                Some(bits) => println!("vmware arch: {bits}-bit"),
                None => println!("vmware arch: unknown"),
            }
            let bits = bitness.unwrap_or_else(vmlh_launcher::own_pointer_width);
            let runtime = vmlh_launcher::runtime_dir();
            for (label, name) in [
                ("runner", vmlh_launcher::runner_name(bits)),
                ("hook dll", vmlh_launcher::hook_dll_name(bits)),
            ] {
                let path = runtime.join(name);
                println!(
                    "{label}: {} ({})",
                    path.display(),
                    if path.is_file() { "present" } else { "missing" }
                );
            }
        }
        None => println!("install dir: not found (set VMLH_INSTALL_DIR)"),
    }
    println!("pack root: {}", default_pack_root().display());
    println!("reference: {}", default_reference_path().display());
    println!(
        "cache root: {}",
        vmlh_launcher::data_root().join("cache").display()
    );
    Ok(())
}

fn run_launcher(args: RunArgs) -> Result<()> {
    let launcher = launcher_dir().join("vmlh-run.exe");
    if !launcher.is_file() {
        bail!(
            "{} not found; build the workspace first",
            launcher.display()
        );
    }
    let status = ProcessCommand::new(&launcher)
        .args(&args.args)
        .status()
        .with_context(|| format!("cannot start {}", launcher.display()))?;
    if !status.success() {
        bail!("launcher exited with {:?}", status.code());
    }
    Ok(())
}

fn print_issues(issues: &[Issue]) {
    for issue in issues {
        let level = match issue.severity {
            Severity::Error => "ERROR",
            Severity::Warning => "WARN ",
            Severity::Info => "INFO ",
        };
        eprintln!("{level} {} [{}] {}", issue.key, issue.module, issue.message);
    }
}

fn resolve_packs(paths: &[PathBuf], locale: Option<&str>) -> Result<Vec<Pack>> {
    let mut dirs = paths.to_vec();
    if dirs.is_empty() {
        let root = default_pack_root();
        if let Some(locale) = locale {
            dirs.push(root.join(locale));
        } else if root.is_dir() {
            for entry in fs::read_dir(&root)? {
                let path = entry?.path();
                if path.join("pack.json").is_file() {
                    dirs.push(path);
                }
            }
        }
    }
    if dirs.is_empty() {
        bail!("no language packs found; pass --pack or create one with vmlh packs init");
    }
    let mut packs = Vec::new();
    for dir in dirs {
        let pack =
            Pack::load(&dir).map_err(|error| anyhow::anyhow!("{}: {error}", dir.display()))?;
        packs.push(pack);
    }
    Ok(packs)
}

fn load_reference(path: Option<&Path>) -> Result<Reference> {
    let path = path
        .map(Path::to_path_buf)
        .unwrap_or_else(default_reference_path);
    load_reference_at(&path)
}

fn load_reference_at(path: &Path) -> Result<Reference> {
    let bytes = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("invalid reference {}", path.display()))
}

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let bytes = serde_json::to_vec_pretty(value)?;
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, path)?;
    Ok(())
}

fn launcher_dir() -> PathBuf {
    vmlh_launcher::runtime_dir()
}

fn default_pack_root() -> PathBuf {
    let local = PathBuf::from("packs");
    if local.is_dir() {
        return local;
    }
    vmlh_launcher::default_pack_root()
}

fn default_reference_path() -> PathBuf {
    let local = PathBuf::from("reference.json");
    if local.is_file() {
        return local;
    }
    vmlh_launcher::default_reference_path()
}
