//! Launch VMware Workstation with the locale-hook DLL injected.
//!
//! The launcher is deliberately small:
//!   1. resolve the VMware installation from its registry entry (no hard-coded path),
//!   2. compose the requested language pack into a cached .vmsg file,
//!   3. start VMware with ShellExecuteEx and the target locale, and
//!   4. inject the hook DLL before the UI reads its message catalog.
//!
//! If injection fails the launcher still leaves VMware running unlocalized and
//! records the reason in the launcher log.

use std::collections::BTreeMap;
use std::ffi::{c_void, OsStr, OsString};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows_sys::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use vmlh_core::pack::{compose, Pack};
use vmlh_core::{normalize_locale, Reference};

const DEFAULT_LOCALE: &str = "zh_CN";
/// Set on the child process when this launcher handed over to the other
/// architecture, so a mismatch cannot bounce between the two binaries forever.
const DELEGATED_ENV: &str = "VMLH_DELEGATED";
const REGISTRY_KEYS: [&str; 2] = [
    "SOFTWARE\\VMware, Inc.\\VMware Workstation",
    "SOFTWARE\\WOW6432Node\\VMware, Inc.\\VMware Workstation",
];
const INFINITE: u32 = 0xFFFF_FFFF;

/// Optional user configuration stored in the data directory.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileConfig {
    locale: Option<String>,
    packs: Option<Vec<PathBuf>>,
    install_dir: Option<PathBuf>,
    reference: Option<PathBuf>,
}

#[derive(Debug, Default)]
struct LaunchOptions {
    locale: Option<String>,
    packs: Vec<PathBuf>,
    reference: Option<PathBuf>,
    install_dir: Option<PathBuf>,
    catalog: Option<PathBuf>,
    state_file: Option<PathBuf>,
    legacy_ja: bool,
    vmnetcfg: bool,
    vmware_args: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HookSidecar {
    locale: String,
    catalog: String,
    #[serde(default)]
    install_dir: String,
    #[serde(default)]
    log_dir: String,
    #[serde(default)]
    resources: BTreeMap<String, String>,
    #[serde(default)]
    text_map: String,
}

#[derive(Debug)]
struct PreparedCatalog {
    catalog: PathBuf,
    locale: String,
    resources: BTreeMap<String, String>,
    text_map: Option<PathBuf>,
}

/// Consume the value that follows a flag.
fn take_value<'a>(args: &'a [OsString], index: &mut usize, flag: &str) -> Result<&'a OsStr> {
    let value = args
        .get(*index)
        .with_context(|| format!("{flag} requires a value"))?;
    *index += 1;
    Ok(value.as_os_str())
}

/// Entry point used by the binary.
pub fn run_from_args(args: Vec<OsString>) -> Result<i32> {
    let mut options = LaunchOptions::default();
    let mut index = 0usize;
    let mut passthrough = false;
    while index < args.len() {
        let argument = args[index].to_string_lossy().into_owned();
        index += 1;
        if passthrough {
            options.vmware_args.push(argument);
            continue;
        }
        match argument.as_str() {
            "--" => passthrough = true,
            "--locale" => {
                options.locale = Some(
                    take_value(&args, &mut index, "--locale")?
                        .to_string_lossy()
                        .into_owned(),
                );
            }
            "--pack" => options
                .packs
                .push(PathBuf::from(take_value(&args, &mut index, "--pack")?)),
            "--reference" => {
                options.reference =
                    Some(PathBuf::from(take_value(&args, &mut index, "--reference")?));
            }
            "--install-dir" => {
                options.install_dir = Some(PathBuf::from(take_value(
                    &args,
                    &mut index,
                    "--install-dir",
                )?));
            }
            "--catalog" => {
                options.catalog = Some(PathBuf::from(take_value(&args, &mut index, "--catalog")?));
            }
            "--state-file" => {
                options.state_file = Some(PathBuf::from(take_value(
                    &args,
                    &mut index,
                    "--state-file",
                )?));
            }
            "--legacy-ja" => options.legacy_ja = true,
            "--vmnetcfg" => options.vmnetcfg = true,
            "--help" | "-h" => {
                println!("{}", usage());
                return Ok(0);
            }
            other => options.vmware_args.push(other.to_string()),
        }
    }
    launch(options, &args)
}

pub fn usage() -> String {
    [
        "vmlh-run [OPTIONS] [--] [VMWARE_ARGUMENTS...]",
        "",
        "  --locale <tag>       target locale (default: zh_CN)",
        "  --pack <dir>         language pack directory (repeatable)",
        "  --reference <file>   English reference snapshot (coverage report)",
        "  --catalog <file>     use a prebuilt .vmsg instead of composing packs",
        "  --state-file <json>  resume from a prepared launch-state sidecar",
        "  --legacy-ja          temporarily redirect vmui/vmappsdk to the ja satellites",
        "  --vmnetcfg           launch Virtual Network Editor instead of Workstation",
        "  --install-dir <dir>  override the detected VMware installation",
        "",
        "With no options the launcher uses the packs shipped next to it and the",
        "locale stored in the optional config file.",
    ]
    .join("\n")
}

/// Resolve the installation directory.
///
/// Priority: explicit option, VMLH_INSTALL_DIR, the VMware registry entries.
/// A hard-coded Program Files path is intentionally not used.
pub fn detect_install_dir() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("VMLH_INSTALL_DIR") {
        let path = PathBuf::from(value);
        if path.join("vmware.exe").is_file() {
            return Some(path);
        }
    }
    for key in REGISTRY_KEYS {
        for value in ["InstallPath", "InstallPath64"] {
            if let Some(found) = registry_string(key, value) {
                let path = PathBuf::from(found.trim_end_matches(['\\', '/']));
                if path.join("vmware.exe").is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}

/// Product version reported by the VMware registry entry, or `unknown`.
pub fn product_version() -> String {
    for key in REGISTRY_KEYS {
        if let Some(found) = registry_string(key, "ProductVersion") {
            if !found.is_empty() {
                return found;
            }
        }
    }
    "unknown".to_string()
}

fn launch(options: LaunchOptions, raw_args: &[OsString]) -> Result<i32> {
    if let Some(state_file) = options.state_file.as_deref() {
        let (install_dir, prepared) = prepared_from_state_file(state_file)?;
        log_event(&format!(
            "launch_state file={} install_dir={} locale={} catalog={}",
            state_file.display(),
            install_dir.display(),
            prepared.locale,
            prepared.catalog.display()
        ));
        return finish_launch(&options, raw_args, install_dir, prepared);
    }
    let config = load_config();
    let install_dir = options
        .install_dir
        .clone()
        .or_else(|| config.install_dir.clone())
        .or_else(detect_install_dir)
        .context("VMware Workstation was not found; pass --install-dir")?;
    let target_name = if options.vmnetcfg {
        "vmnetcfg.exe"
    } else {
        "vmware.exe"
    };
    let target = install_dir.join(target_name);
    if !target.is_file() {
        bail!("{} does not exist", target.display());
    }

    // A process can only inject a DLL of its own architecture. Workstation 25H2
    // ships a 32-bit vmware.exe, so a 64-bit launcher hands over to the 32-bit
    // one (and vice versa) before doing any work.
    if let Some(runner) = delegated_runner(&target)? {
        return delegate(&runner, raw_args);
    }

    let locale = resolve_locale(&options, &config)?;
    let prepared = match &options.catalog {
        Some(catalog) => {
            if !catalog.is_file() {
                bail!("catalog {} does not exist", catalog.display());
            }
            PreparedCatalog {
                catalog: catalog.clone(),
                locale: locale.clone(),
                resources: BTreeMap::new(),
                text_map: None,
            }
        }
        None => prepare_catalog(&install_dir, &locale, &options, &config)?,
    };
    finish_launch(&options, raw_args, install_dir, prepared)
}

fn finish_launch(
    options: &LaunchOptions,
    raw_args: &[OsString],
    install_dir: PathBuf,
    prepared: PreparedCatalog,
) -> Result<i32> {
    let target_name = if options.vmnetcfg {
        "vmnetcfg.exe"
    } else {
        "vmware.exe"
    };
    let target = install_dir.join(target_name);
    if !target.is_file() {
        bail!("{} does not exist", target.display());
    }
    if let Some(runner) = delegated_runner(&target)? {
        return delegate(&runner, raw_args);
    }
    let hook_dll = find_hook_dll()?;
    write_sidecars(&hook_dll, &prepared, &install_dir)?;
    log_event(&format!(
        "launch target={} locale={} catalog={} version={}",
        target_name,
        prepared.locale,
        prepared.catalog.display(),
        product_version()
    ));

    let parameters = build_parameters(&prepared.locale, &options.vmware_args);
    let working_dir = if options.vmnetcfg {
        install_dir.clone()
    } else {
        runtime_dir()
    };
    let process = start_target(&target, &parameters, &working_dir)?;
    match unsafe { inject(process, &hook_dll) } {
        Ok(()) => log_event(&format!("hook injected into pid {}", process_pid(process))),
        Err(error) => log_event(&format!(
            "injection failed, continuing unlocalized: {error:#}"
        )),
    }
    unsafe { CloseHandle(process) };
    Ok(0)
}

fn prepared_from_state_file(path: &Path) -> Result<(PathBuf, PreparedCatalog)> {
    let bytes =
        fs::read(path).with_context(|| format!("cannot read launch state {}", path.display()))?;
    let state: HookSidecar = serde_json::from_slice(&bytes)
        .with_context(|| format!("invalid launch state {}", path.display()))?;
    if state.locale.trim().is_empty() {
        bail!("launch state {} does not record a locale", path.display());
    }
    let locale = normalize_locale(&state.locale).context("invalid locale in launch state")?;
    if state.install_dir.is_empty() {
        bail!("launch state {} does not record installDir", path.display());
    }
    let install_dir = fs::canonicalize(&state.install_dir).with_context(|| {
        format!(
            "installation directory {} recorded in launch state does not exist",
            state.install_dir
        )
    })?;
    if !install_dir.is_dir() {
        bail!(
            "installation path {} recorded in launch state is not a directory",
            install_dir.display()
        );
    }
    if state.catalog.is_empty() {
        bail!("launch state {} does not record a catalog", path.display());
    }
    let catalog = fs::canonicalize(&state.catalog).with_context(|| {
        format!(
            "catalog {} recorded in launch state does not exist",
            state.catalog
        )
    })?;
    if !catalog.is_file() {
        bail!(
            "catalog {} recorded in launch state is not a file",
            catalog.display()
        );
    }
    let resources = state
        .resources
        .into_iter()
        .filter_map(|(kind, value)| {
            fs::canonicalize(value)
                .ok()
                .filter(|path| path.is_file())
                .map(|path| (kind, path.display().to_string()))
        })
        .collect();
    let text_map = if state.text_map.is_empty() {
        None
    } else {
        fs::canonicalize(&state.text_map)
            .ok()
            .filter(|path| path.is_file())
    };
    Ok((
        install_dir,
        PreparedCatalog {
            catalog,
            locale,
            resources,
            text_map,
        },
    ))
}

fn resolve_locale(options: &LaunchOptions, config: &FileConfig) -> Result<String> {
    let requested = options
        .locale
        .clone()
        .or_else(|| config.locale.clone())
        .or_else(|| std::env::var("VMLH_LOCALE").ok())
        .unwrap_or_else(|| DEFAULT_LOCALE.to_string());
    normalize_locale(&requested).context("invalid locale")
}

fn prepare_catalog(
    install_dir: &Path,
    locale: &str,
    options: &LaunchOptions,
    config: &FileConfig,
) -> Result<PreparedCatalog> {
    let pack_dirs = if !options.packs.is_empty() {
        options.packs.clone()
    } else if let Some(packs) = &config.packs {
        packs.clone()
    } else {
        vec![default_pack_root().join(locale)]
    };
    let pack_dirs: Vec<PathBuf> = pack_dirs
        .into_iter()
        .map(|path| {
            if path.is_absolute() {
                path
            } else {
                runtime_dir().join(path)
            }
        })
        .collect();

    let mut packs = Vec::new();
    for dir in &pack_dirs {
        if !dir.is_dir() {
            bail!("language pack directory {} does not exist", dir.display());
        }
        let pack =
            Pack::load(dir).map_err(|error| anyhow::anyhow!("{}: {error}", dir.display()))?;
        packs.push(pack);
    }

    let reference = match &options.reference {
        Some(path) => Some(load_reference(path)?),
        None => {
            let path = config
                .reference
                .clone()
                .unwrap_or_else(default_reference_path);
            if path.is_file() {
                Some(load_reference(&path)?)
            } else {
                None
            }
        }
    };

    let text_map = pack_dirs
        .iter()
        .map(|directory| directory.join("text-map.json"))
        .find(|path| path.is_file());
    let result = compose(&packs, reference.as_ref());
    let version = sanitize_component(&product_version());
    let directory = data_root().join("cache").join(version);
    fs::create_dir_all(&directory)
        .with_context(|| format!("cannot create cache directory {}", directory.display()))?;
    let catalog = directory.join(format!(
        "{}-{}.vmsg",
        locale,
        &result.report.sha256[..16.min(result.report.sha256.len())]
    ));
    let temporary = catalog.with_extension("vmsg.tmp");
    fs::write(&temporary, result.vmsg.to_bytes())
        .with_context(|| format!("cannot write {}", temporary.display()))?;
    fs::rename(&temporary, &catalog)
        .with_context(|| format!("cannot finalize {}", catalog.display()))?;
    let report = catalog.with_extension("report.json");
    let _ = fs::write(report, serde_json::to_vec_pretty(&result.report)?);

    // Default: use VMware's built-in English UI resources and translate them
    // at runtime.  Japanese satellites are available only as a temporary
    // compatibility escape hatch for one release.
    let mut resources = BTreeMap::new();
    if options.legacy_ja {
        for kind in ["vmui", "vmappsdk"] {
            let candidate = install_dir
                .join("messages")
                .join("ja")
                .join(format!("{kind}-ja.dll"));
            if candidate.is_file() {
                resources.insert(kind.to_string(), candidate.display().to_string());
            }
        }
    }
    Ok(PreparedCatalog {
        catalog,
        locale: locale.to_string(),
        resources,
        text_map,
    })
}

/// Pointer width of this binary.
pub const fn own_pointer_width() -> u32 {
    if cfg!(target_pointer_width = "64") {
        64
    } else {
        32
    }
}

/// Architecture of the installed `vmware.exe`.
pub fn vmware_bitness(install_dir: &Path) -> Option<u32> {
    vmlh_core::pe::read(&install_dir.join("vmware.exe"))
        .and_then(vmlh_core::pe::Bitness::pointer_width)
}

/// Hook DLL that matches `bits` in an installed layout.
pub fn hook_dll_name(bits: u32) -> &'static str {
    if bits == 32 {
        "vmlh-hook32.dll"
    } else {
        "vmlh-hook.dll"
    }
}

/// Launcher binary that matches `bits`.
pub fn runner_name(bits: u32) -> &'static str {
    if bits == 32 {
        "vmlh-run32.exe"
    } else {
        "vmlh-run.exe"
    }
}

/// The launcher to hand over to when VMware was built for the other
/// architecture. Returns `None` when this binary already matches.
fn delegated_runner(vmware: &Path) -> Result<Option<PathBuf>> {
    if std::env::var_os(DELEGATED_ENV).is_some() {
        return Ok(None);
    }
    let Some(target_bits) =
        vmlh_core::pe::read(vmware).and_then(vmlh_core::pe::Bitness::pointer_width)
    else {
        // Unknown executable format: let the normal path try and log the failure.
        return Ok(None);
    };
    if target_bits == own_pointer_width() {
        return Ok(None);
    }
    let runner = runtime_dir().join(runner_name(target_bits));
    // A developer build is called `vmlh-run.exe` in every target directory, so a
    // name match here means "this binary", not a sibling of the other bitness.
    if runner == runtime_dir().join(runner_name(own_pointer_width())) || !runner.is_file() {
        bail!(
            "VMware Workstation is {target_bits}-bit but {} is missing; install the matching runtime or reinstall VMware Locale Hook",
            runner.display()
        );
    }
    Ok(Some(runner))
}

fn delegate(program: &Path, raw_args: &[OsString]) -> Result<i32> {
    log_event(&format!("delegating to {}", program.display()));
    let status = std::process::Command::new(program)
        .args(raw_args)
        .env(DELEGATED_ENV, "1")
        .status()
        .with_context(|| format!("cannot start {}", program.display()))?;
    Ok(status.code().unwrap_or(1))
}

fn find_hook_dll() -> Result<PathBuf> {
    let directory = runtime_dir();
    // Installed layouts rename the 32-bit build; the raw cargo output is kept as
    // a fallback so a developer build can be run straight from its target dir.
    let names: &[&str] = if own_pointer_width() == 32 {
        &["vmlh-hook32.dll", "vmlh_hook32.dll", "vmlh_hook.dll"]
    } else {
        &["vmlh-hook.dll", "vmlh_hook.dll"]
    };
    names
        .iter()
        .map(|name| directory.join(name))
        .find(|path| path.is_file())
        .with_context(|| {
            format!(
                "{} hook DLL not found in {}",
                own_pointer_width(),
                directory.display()
            )
        })
}

fn write_sidecars(hook_dll: &Path, prepared: &PreparedCatalog, install_dir: &Path) -> Result<()> {
    let sidecar = HookSidecar {
        locale: prepared.locale.clone(),
        catalog: prepared.catalog.display().to_string(),
        install_dir: install_dir.display().to_string(),
        log_dir: log_dir().display().to_string(),
        resources: prepared.resources.clone(),
        text_map: prepared
            .text_map
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
    };
    let bytes = serde_json::to_vec_pretty(&sidecar)?;
    // Primary location: next to the hook DLL (the DLL reads it when environment
    // variables are unavailable, as with ShellExecuteEx).
    if let Err(error) = fs::write(hook_dll.with_file_name("vmlh-hook.json"), &bytes) {
        log_event(&format!("cannot write sidecar next to hook DLL: {error}"));
    }
    // Secondary location: the per-user data directory, for read-only runtimes.
    let data_sidecar = data_root().join("hook.json");
    if let Some(parent) = data_sidecar.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(data_sidecar, bytes);
    Ok(())
}

fn build_parameters(locale: &str, extra: &[String]) -> String {
    let has_locale = extra
        .iter()
        .any(|argument| argument == "--locale" || argument.starts_with("--locale="));
    let mut parts = Vec::new();
    if !has_locale {
        parts.push("--locale".to_string());
        parts.push(quote(locale));
    }
    parts.extend(extra.iter().cloned());
    parts.join(" ")
}

fn quote(value: &str) -> String {
    if value.contains(' ') || value.is_empty() {
        format!("\"{value}\"")
    } else {
        value.to_string()
    }
}

fn start_target(target: &Path, parameters: &str, working_dir: &Path) -> Result<HANDLE> {
    let file: Vec<u16> = target
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let parameters: Vec<u16> = OsStr::new(parameters)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let directory: Vec<u16> = working_dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpFile = file.as_ptr();
    info.lpParameters = parameters.as_ptr();
    info.lpDirectory = directory.as_ptr();
    info.nShow = SW_SHOWNORMAL;

    let com_initialized =
        unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) } >= 0;
    let succeeded = unsafe { ShellExecuteExW(&mut info) } != 0;
    if com_initialized {
        unsafe { CoUninitialize() };
    }
    if !succeeded {
        bail!(
            "ShellExecuteExW failed: {}",
            std::io::Error::last_os_error()
        );
    }
    if info.hProcess.is_null() {
        bail!("VMware did not return a process handle");
    }
    Ok(info.hProcess)
}

unsafe fn inject(process: HANDLE, dll: &Path) -> Result<()> {
    let path: Vec<u16> = dll
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let bytes = path.len() * std::mem::size_of::<u16>();
    let remote = VirtualAllocEx(
        process,
        std::ptr::null(),
        bytes,
        MEM_COMMIT | MEM_RESERVE,
        PAGE_READWRITE,
    );
    if remote.is_null() {
        bail!("VirtualAllocEx failed: {}", std::io::Error::last_os_error());
    }
    if WriteProcessMemory(
        process,
        remote,
        path.as_ptr() as *const c_void,
        bytes,
        std::ptr::null_mut(),
    ) == 0
    {
        VirtualFreeEx(process, remote, 0, MEM_RELEASE);
        bail!(
            "WriteProcessMemory failed: {}",
            std::io::Error::last_os_error()
        );
    }
    let kernel32_name: Vec<u16> = OsStr::new("kernel32.dll")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let kernel32 = GetModuleHandleW(kernel32_name.as_ptr());
    if kernel32.is_null() {
        VirtualFreeEx(process, remote, 0, MEM_RELEASE);
        bail!("GetModuleHandleW(kernel32) failed");
    }
    let Some(load_library) = GetProcAddress(kernel32, c"LoadLibraryW".as_ptr() as *const u8) else {
        VirtualFreeEx(process, remote, 0, MEM_RELEASE);
        bail!("GetProcAddress(LoadLibraryW) failed");
    };
    let thread = CreateRemoteThread(
        process,
        std::ptr::null(),
        0,
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            unsafe extern "system" fn(*mut c_void) -> u32,
        >(load_library)),
        remote,
        0,
        std::ptr::null_mut(),
    );
    if thread.is_null() {
        VirtualFreeEx(process, remote, 0, MEM_RELEASE);
        bail!(
            "CreateRemoteThread failed: {}",
            std::io::Error::last_os_error()
        );
    }
    WaitForSingleObject(thread, INFINITE);
    let mut module = 0u32;
    GetExitCodeThread(thread, &mut module);
    CloseHandle(thread);
    VirtualFreeEx(process, remote, 0, MEM_RELEASE);
    if module == 0 {
        bail!("LoadLibraryW did not load the hook DLL");
    }
    Ok(())
}

fn process_pid(process: HANDLE) -> u32 {
    unsafe { windows_sys::Win32::System::Threading::GetProcessId(process) }
}

fn load_config() -> FileConfig {
    let path = data_root().join("config.json");
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn load_reference(path: &Path) -> Result<Reference> {
    let bytes = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("invalid reference {}", path.display()))
}

fn sanitize_component(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            other => other,
        })
        .collect()
}

pub fn runtime_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|profile| PathBuf::from(profile).join("AppData").join("Local"))
        })
        .unwrap_or_else(std::env::temp_dir)
}

/// Per-user data root for packs, cache, logs and configuration.
pub fn data_root() -> PathBuf {
    if let Some(directory) = std::env::var_os("VMLH_DATA_DIR") {
        return PathBuf::from(directory);
    }
    local_app_data().join("VMwareLocaleHook")
}

pub fn log_dir() -> PathBuf {
    data_root().join("logs")
}

pub fn default_pack_root() -> PathBuf {
    let local = runtime_dir().join("packs");
    if local.is_dir() {
        return local;
    }
    data_root().join("packs")
}

pub fn default_reference_path() -> PathBuf {
    let data = data_root().join("reference").join("reference.json");
    if data.is_file() {
        return data;
    }
    runtime_dir().join("reference.json")
}

pub fn log_event(message: &str) {
    let directory = log_dir();
    if fs::create_dir_all(&directory).is_err() {
        return;
    }
    let path = directory.join("launcher.jsonl");
    let line = format!(
        "{{\"ts\":\"{}\",\"message\":{}}}\n",
        timestamp(),
        serde_json::to_string(message).unwrap_or_else(|_| "\"<invalid>\"".to_string())
    );
    let _ = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| std::io::Write::write_all(&mut file, line.as_bytes()));
}

fn timestamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}Z", now.as_secs(), now.subsec_millis())
}

pub fn report_error(message: &str) {
    let wide: Vec<u16> = OsStr::new(message)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let title: Vec<u16> = OsStr::new("VMware Locale Hook")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            std::ptr::null_mut(),
            wide.as_ptr(),
            title.as_ptr(),
            windows_sys::Win32::UI::WindowsAndMessaging::MB_OK
                | windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
        );
    }
}

fn registry_string(subkey: &str, value: &str) -> Option<String> {
    let subkey: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let length = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buffer[..length]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temporary_root() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "vmlh-launcher-state-test-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create temp root");
        root
    }

    #[test]
    fn state_file_preserves_resolved_launch_state() {
        let root = temporary_root();
        let install_dir = root.join("VMware Workstation");
        fs::create_dir_all(&install_dir).expect("create install dir");
        let catalog = root.join("zh_CN-selected.vmsg");
        fs::write(&catalog, b"catalog").expect("write catalog");
        let resource = root.join("vmui-ja.dll");
        fs::write(&resource, b"resource").expect("write resource");
        let text_map = root.join("text-map.json");
        fs::write(&text_map, b"{}").expect("write text map");
        let state_path = root.join("vmlh-hook.json");
        let state = HookSidecar {
            locale: "zh_CN".to_string(),
            catalog: catalog.display().to_string(),
            install_dir: install_dir.display().to_string(),
            log_dir: String::new(),
            resources: BTreeMap::from([("vmui".to_string(), resource.display().to_string())]),
            text_map: text_map.display().to_string(),
        };
        fs::write(&state_path, serde_json::to_vec(&state).unwrap()).expect("write state");

        let expected_dir = fs::canonicalize(&install_dir).expect("canonical install dir");
        let expected_catalog = fs::canonicalize(&catalog).expect("canonical catalog");
        let expected_resource = fs::canonicalize(&resource)
            .expect("canonical resource")
            .to_string_lossy()
            .into_owned();
        let expected_text_map = fs::canonicalize(&text_map).ok();
        let loaded = prepared_from_state_file(&state_path);
        let _ = fs::remove_dir_all(&root);
        let (resolved_dir, prepared) = loaded.expect("load state");
        assert_eq!(resolved_dir, expected_dir);
        assert_eq!(prepared.locale, "zh_CN");
        assert_eq!(prepared.catalog, expected_catalog);
        assert_eq!(
            prepared.resources.get("vmui").map(String::as_str),
            Some(expected_resource.as_str())
        );
        assert_eq!(prepared.text_map, expected_text_map);
    }

    #[test]
    fn state_file_rejects_missing_catalog() {
        let root = temporary_root();
        let install_dir = root.join("install");
        fs::create_dir_all(&install_dir).expect("create install dir");
        let state_path = root.join("state.json");
        let state = HookSidecar {
            locale: "zh_CN".to_string(),
            catalog: root.join("missing.vmsg").display().to_string(),
            install_dir: install_dir.display().to_string(),
            log_dir: String::new(),
            resources: BTreeMap::new(),
            text_map: String::new(),
        };
        fs::write(&state_path, serde_json::to_vec(&state).unwrap()).expect("write state");
        let loaded = prepared_from_state_file(&state_path);
        let _ = fs::remove_dir_all(&root);
        assert!(loaded.is_err());
    }
}
