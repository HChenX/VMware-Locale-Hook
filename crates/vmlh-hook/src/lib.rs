#![cfg(windows)]

use std::collections::{BTreeMap, HashSet};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

pub(crate) use crate::font_util::{wide_nul, wide_string};
use minhook::MinHook;
use serde::Deserialize;
use vmlh_core::paths::{plan_redirect, HookConfig, Redirect};

use windows_sys::Win32::Foundation::{HANDLE, HMODULE};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, INVALID_FILE_ATTRIBUTES};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

mod child;
mod combo;
mod controls;
mod dialogs;
mod elevation;
mod font_fallback;
mod font_substitute;
mod font_util;
mod gdi_text;
mod internal_hooks;
mod layout;
mod locale_hook;
mod menu;
mod resource;
mod text_bridge;
mod window_registry;

type CreateFileWFn = unsafe extern "system" fn(
    *const u16,
    u32,
    u32,
    *const SECURITY_ATTRIBUTES,
    u32,
    u32,
    HANDLE,
) -> HANDLE;
type GetFileAttributesWFn = unsafe extern "system" fn(*const u16) -> u32;
type LoadLibraryExWFn = unsafe extern "system" fn(*const u16, HANDLE, u32) -> HMODULE;

const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_WRITE_DATA: u32 = 0x0000_0002;
const FILE_APPEND_DATA: u32 = 0x0000_0004;
const DELETE_ACCESS: u32 = 0x0001_0000;
const CREATE_ALWAYS: u32 = 2;
const TRUNCATE_EXISTING: u32 = 5;
const DLL_PROCESS_ATTACH: u32 = 1;

static CONFIG: OnceLock<HookConfig> = OnceLock::new();
static LOG: OnceLock<Mutex<File>> = OnceLock::new();
static ORIGINAL_CREATE_FILE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_GET_ATTRIBUTES: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_LOAD_LIBRARY: AtomicUsize = AtomicUsize::new(0);
static LOG_DIRECTORY: OnceLock<String> = OnceLock::new();

/// # Safety
/// Called by the Windows loader with a valid module handle.
#[no_mangle]
pub unsafe extern "system" fn DllMain(
    _module: HMODULE,
    reason: u32,
    _reserved: *mut c_void,
) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        let _ = std::panic::catch_unwind(|| unsafe {
            initialize(_module);
        });
    }
    1
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SidecarConfig {
    locale: String,
    catalog: String,
    #[serde(default)]
    install_dir: String,
    #[serde(default)]
    log_dir: String,
    #[serde(default)]
    resources: BTreeMap<String, String>,
}

fn config_from_environment() -> Option<(HookConfig, String)> {
    let catalog = std::env::var_os("VMLH_CATALOG").map(PathBuf::from)?;
    if !catalog.is_file() {
        return None;
    }
    let mut resources = BTreeMap::new();
    for (kind, variable) in [("vmui", "VMLH_RES_VMUI"), ("vmappsdk", "VMLH_RES_VMAPPSDK")] {
        if let Some(path) = std::env::var_os(variable) {
            let path = PathBuf::from(path);
            if path.is_file() {
                resources.insert(kind.to_string(), path.display().to_string());
            }
        }
    }
    let config = HookConfig {
        locale: std::env::var("VMLH_LOCALE").unwrap_or_default(),
        catalog: catalog.display().to_string(),
        install_dir: std::env::var("VMLH_INSTALL_DIR").unwrap_or_default(),
        force_catalog: std::env::var("VMLH_FORCE_CATALOG").ok().as_deref() != Some("0"),
        resources,
    };
    Some((config, std::env::var("VMLH_LOG_DIR").unwrap_or_default()))
}

unsafe fn config_from_sidecar(module: HMODULE) -> Option<(HookConfig, String)> {
    let path = module_path(module);
    if path.as_os_str().is_empty() {
        return None;
    }
    let mut candidates = vec![path.with_file_name("vmlh-hook.json")];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("VMwareLocaleHook")
                .join("hook.json"),
        );
    }
    let parsed: SidecarConfig = candidates.iter().find_map(|path| {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
    })?;
    let catalog = PathBuf::from(&parsed.catalog);
    if !catalog.is_file() {
        return None;
    }
    let resources = parsed
        .resources
        .into_iter()
        .filter(|(_, path)| Path::new(path).is_file())
        .collect();
    let config = HookConfig {
        locale: parsed.locale,
        catalog: catalog.display().to_string(),
        install_dir: parsed.install_dir,
        force_catalog: true,
        resources,
    };
    Some((config, parsed.log_dir))
}

fn module_path(module: HMODULE) -> PathBuf {
    let mut buffer = vec![0u16; 32768];
    let length =
        unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if length == 0 {
        return PathBuf::new();
    }
    PathBuf::from(String::from_utf16_lossy(&buffer[..length]))
}

unsafe fn initialize(module: HMODULE) {
    let env_abi = std::env::var("VMLH_HOOK_ABI").ok();
    let (config, log_directory) = if env_abi.as_deref() == Some("1") {
        match config_from_environment() {
            Some(value) => value,
            None => return,
        }
    } else {
        match config_from_sidecar(module) {
            Some(value) => value,
            None => return,
        }
    };
    let _ = LOG_DIRECTORY.set(log_directory);
    let _ = CONFIG.set(config);
    let ui_profile = is_ui_process(current_process_name());

    let mut installed = 0usize;
    for dll in ["kernelbase.dll", "kernel32.dll"] {
        if ORIGINAL_CREATE_FILE.load(Ordering::Relaxed) == 0 {
            if let Ok(original) =
                MinHook::create_hook_api(dll, "CreateFileW", create_file_w as *mut c_void)
            {
                ORIGINAL_CREATE_FILE.store(original as usize, Ordering::Relaxed);
                installed += 1;
            }
        }
        if ORIGINAL_GET_ATTRIBUTES.load(Ordering::Relaxed) == 0 {
            if let Ok(original) = MinHook::create_hook_api(
                dll,
                "GetFileAttributesW",
                get_file_attributes_w as *mut c_void,
            ) {
                ORIGINAL_GET_ATTRIBUTES.store(original as usize, Ordering::Relaxed);
                installed += 1;
            }
        }
        if ORIGINAL_LOAD_LIBRARY.load(Ordering::Relaxed) == 0 {
            if let Ok(original) =
                MinHook::create_hook_api(dll, "LoadLibraryExW", load_library_ex_w as *mut c_void)
            {
                ORIGINAL_LOAD_LIBRARY.store(original as usize, Ordering::Relaxed);
                installed += 1;
            }
        }
    }
    let file_hooks = installed;
    let hook_path = module_path(module);
    let mut text_hooks = 0usize;
    let mut bridge_hooks = 0usize;
    let mut dialog_hooks = 0usize;
    let mut control_hooks = 0usize;
    let mut font_fallbacks = 0usize;
    let mut font_substitutions = 0usize;
    let mut resource_hooks = 0usize;
    let mut locale_hooks = 0usize;
    if ui_profile {
        text_bridge::load_default(module);
        text_hooks = gdi_text::install();
        bridge_hooks = text_bridge::install();
        dialog_hooks = dialogs::install();
        control_hooks = controls::install();
        font_fallbacks = font_fallback::install(module);
        font_substitutions = font_substitute::install();
        resource_hooks = resource::install();
        locale_hooks = locale_hook::install();
        text_hooks += menu::install();
        text_hooks += combo::install();
    }
    let internal_hooks = if ui_profile {
        internal_hooks::install()
    } else {
        0
    };
    let mut child_hook = child::install(&hook_path) as usize;
    if current_process_name().eq_ignore_ascii_case("vmnetcfg.exe") {
        child_hook += elevation::install();
    }
    installed += text_hooks
        + bridge_hooks
        + dialog_hooks
        + control_hooks
        + font_fallbacks
        + font_substitutions
        + resource_hooks
        + locale_hooks
        + internal_hooks
        + child_hook;
    if installed == 0 {
        log("hook_install_failed: no API could be hooked");
        return;
    }
    if MinHook::enable_all_hooks().is_err() {
        log("hook_enable_failed");
        return;
    }
    log(&format!(
        "hook_install_ok arch={} profile={} installed={installed} file={file_hooks} text={text_hooks} bridge={bridge_hooks} dialog={dialog_hooks} controls={control_hooks} fontfallback={font_fallbacks} fontsubst={font_substitutions} resource={resource_hooks} localehook={locale_hooks} internal={internal_hooks} child={child_hook} locale={} catalog={}",
        if cfg!(target_pointer_width = "64") { 64 } else { 32 },
        if ui_profile { "ui" } else { "file" },
        CONFIG
            .get()
            .map(|config| config.locale.as_str())
            .unwrap_or(""),
        CONFIG
            .get()
            .map(|config| config.catalog.as_str())
            .unwrap_or("")
    ));
}

unsafe fn call_original_create_file(
    path: *const u16,
    access: u32,
    share: u32,
    attributes: *const SECURITY_ATTRIBUTES,
    disposition: u32,
    flags: u32,
    template: HANDLE,
) -> HANDLE {
    let address = ORIGINAL_CREATE_FILE.load(Ordering::Relaxed);
    if address == 0 {
        return 0usize as HANDLE;
    }
    let call: CreateFileWFn = std::mem::transmute(address);
    call(
        path,
        access,
        share,
        attributes,
        disposition,
        flags,
        template,
    )
}

unsafe extern "system" fn create_file_w(
    path: *const u16,
    access: u32,
    share: u32,
    attributes: *const SECURITY_ATTRIBUTES,
    disposition: u32,
    flags: u32,
    template: HANDLE,
) -> HANDLE {
    if access & (GENERIC_WRITE | FILE_WRITE_DATA | FILE_APPEND_DATA | DELETE_ACCESS) != 0
        || disposition == CREATE_ALWAYS
        || disposition == TRUNCATE_EXISTING
    {
        return call_original_create_file(
            path,
            access,
            share,
            attributes,
            disposition,
            flags,
            template,
        );
    }
    if let Some(target) = redirect_target(path) {
        let wide = wide_nul(&target);
        log(&format!(
            "redirect_create_file from={} to={}",
            wide_string(path),
            target
        ));
        return call_original_create_file(
            wide.as_ptr(),
            access,
            share,
            attributes,
            disposition,
            flags,
            template,
        );
    }
    call_original_create_file(
        path,
        access,
        share,
        attributes,
        disposition,
        flags,
        template,
    )
}

unsafe fn call_original_get_attributes(path: *const u16) -> u32 {
    let address = ORIGINAL_GET_ATTRIBUTES.load(Ordering::Relaxed);
    if address == 0 {
        return INVALID_FILE_ATTRIBUTES;
    }
    let call: GetFileAttributesWFn = std::mem::transmute(address);
    call(path)
}

unsafe extern "system" fn get_file_attributes_w(path: *const u16) -> u32 {
    if let Some(target) = redirect_target(path) {
        let wide = wide_nul(&target);
        return call_original_get_attributes(wide.as_ptr());
    }
    if is_locale_directory(path) {
        return FILE_ATTRIBUTE_DIRECTORY;
    }
    call_original_get_attributes(path)
}

unsafe fn call_original_load_library(path: *const u16, file: HANDLE, flags: u32) -> HMODULE {
    let address = ORIGINAL_LOAD_LIBRARY.load(Ordering::Relaxed);
    if address == 0 {
        return 0usize as HMODULE;
    }
    let call: LoadLibraryExWFn = std::mem::transmute(address);
    call(path, file, flags)
}

unsafe extern "system" fn load_library_ex_w(path: *const u16, file: HANDLE, flags: u32) -> HMODULE {
    if let Some(target) = redirect_target(path) {
        let wide = wide_nul(&target);
        log(&format!(
            "redirect_load_library from={} to={}",
            wide_string(path),
            target
        ));
        return call_original_load_library(wide.as_ptr(), file, flags);
    }
    call_original_load_library(path, file, flags)
}

static PROCESS_NAME: OnceLock<String> = OnceLock::new();
static DENIED_CATALOGS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

unsafe fn current_process_name() -> &'static str {
    PROCESS_NAME.get_or_init(|| {
        let mut buffer = vec![0u16; 32768];
        let length = GetModuleFileNameW(
            std::ptr::null_mut(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
        ) as usize;
        if length == 0 {
            return String::new();
        }
        let path = PathBuf::from(String::from_utf16_lossy(&buffer[..length]));
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

/// Executables that render VMware UI. They receive the full hook set (text,
/// fonts, layout, menus). Other executables below the installation directory
/// still receive the hook so they can read the localized catalog and propagate
/// injection to their own children, but run in a file-only profile.
const UI_EXES: [&str; 5] = [
    "vmware.exe",
    "vmnetcfg.exe",
    "vmware-tray.exe",
    "vmware-kvm.exe",
    "vmware-remotemks.exe",
];

pub(crate) fn is_ui_process(name: &str) -> bool {
    UI_EXES
        .iter()
        .any(|candidate| name.eq_ignore_ascii_case(candidate))
}

unsafe fn redirect_target(path: *const u16) -> Option<String> {
    let config = CONFIG.get()?;
    let text = wide_string(path);
    let decision = plan_redirect(&text, config)?;
    if let Redirect::Catalog = &decision {
        let file = text.rsplit(['\\', '/']).next().unwrap_or_default();
        if !file.eq_ignore_ascii_case("vmware.vmsg") && !is_ui_process(current_process_name()) {
            let key = format!("{}|{}", current_process_name(), file);
            let denied = DENIED_CATALOGS.get_or_init(|| Mutex::new(HashSet::new()));
            if let Ok(mut denied) = denied.lock() {
                if denied.insert(key) {
                    log(&format!(
                        "redirect_skipped_unknown_catalog process={} file={}",
                        current_process_name(),
                        file
                    ));
                }
            }
            return None;
        }
    }
    match decision {
        Redirect::Catalog => Some(config.catalog.clone()),
        Redirect::Resource(kind) => config.resources.get(&kind).cloned(),
    }
}

unsafe fn is_locale_directory(path: *const u16) -> bool {
    let Some(config) = CONFIG.get() else {
        return false;
    };
    let text = wide_string(path);
    let lower = text.to_ascii_lowercase();
    let marker = "\\messages\\";
    let Some(index) = lower.rfind(marker) else {
        return false;
    };
    let rest = &text[index + marker.len()..];
    !rest.is_empty() && !rest.contains('\\') && rest.eq_ignore_ascii_case(&config.locale)
}

fn log_file() -> Option<&'static Mutex<File>> {
    if let Some(file) = LOG.get() {
        return Some(file);
    }
    let directory = LOG_DIRECTORY
        .get()
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)?;
    std::fs::create_dir_all(&directory).ok()?;
    let name = format!("hook-{}.jsonl", unsafe { GetCurrentProcessId() });
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join(name))
        .ok()?;
    let _ = LOG.set(Mutex::new(file));
    LOG.get()
}

pub(crate) fn configured_locale() -> Option<String> {
    CONFIG.get().map(|config| config.locale.clone())
}

pub(crate) fn log(message: &str) {
    let Some(file) = log_file() else {
        return;
    };
    if let Ok(mut file) = file.lock() {
        let escaped = message.replace('\\', "\\\\").replace('"', "\\\"");
        let _ = writeln!(
            file,
            "{{\"pid\":{},\"message\":\"{}\"}}",
            unsafe { GetCurrentProcessId() },
            escaped
        );
    }
}
