//! Inject the hook DLL into VMware UI child processes.
//!
//! The Virtual Network Editor runs as `vmnetcfg.exe` and reads its own message
//! catalog. The parent process is hooked, so it can seed the child with the
//! same hook before the child builds its UI.

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use minhook::MinHook;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, OpenProcess, ResumeThread, WaitForSingleObject,
    PROCESS_INFORMATION, STARTUPINFOW,
};

const CREATE_SUSPENDED: u32 = 0x0000_0004;
const INFINITE: u32 = 0xFFFF_FFFF;
const PROCESS_CREATE_THREAD: u32 = 0x0002;
const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
const PROCESS_VM_OPERATION: u32 = 0x0008;
const PROCESS_VM_WRITE: u32 = 0x0020;
const CHILD_ALLOWLIST: [&str; 1] = ["vmnetcfg.exe"];

static ORIGINAL_CREATE_PROCESS: AtomicUsize = AtomicUsize::new(0);
static HOOK_PATH: OnceLock<PathBuf> = OnceLock::new();

type CreateProcessWFn = unsafe extern "system" fn(
    *const u16,
    *mut u16,
    *const SECURITY_ATTRIBUTES,
    *const SECURITY_ATTRIBUTES,
    i32,
    u32,
    *const c_void,
    *const u16,
    *mut STARTUPINFOW,
    *mut PROCESS_INFORMATION,
) -> i32;

/// Install the `CreateProcessW` detour and remember the hook DLL path.
pub unsafe fn install(hook_path: &Path) -> bool {
    let _ = HOOK_PATH.set(hook_path.to_path_buf());
    if ORIGINAL_CREATE_PROCESS.load(Ordering::Relaxed) != 0 {
        return true;
    }
    for module in ["kernelbase.dll", "kernel32.dll"] {
        if let Ok(original) =
            MinHook::create_hook_api(module, "CreateProcessW", create_process_w as *mut c_void)
        {
            ORIGINAL_CREATE_PROCESS.store(original as usize, Ordering::Relaxed);
            return true;
        }
    }
    false
}

unsafe extern "system" fn create_process_w(
    application: *const u16,
    command_line: *mut u16,
    process_attributes: *const SECURITY_ATTRIBUTES,
    thread_attributes: *const SECURITY_ATTRIBUTES,
    inherit_handles: i32,
    creation_flags: u32,
    environment: *const c_void,
    current_directory: *const u16,
    startup_info: *mut STARTUPINFOW,
    process_information: *mut PROCESS_INFORMATION,
) -> i32 {
    let address = ORIGINAL_CREATE_PROCESS.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: CreateProcessWFn = std::mem::transmute(address);
    let target = target_name(application, command_line);
    let inject = wants_injection(&target);
    let caller_suspended = creation_flags & CREATE_SUSPENDED != 0;
    let actual_flags = if inject && !caller_suspended {
        creation_flags | CREATE_SUSPENDED
    } else {
        creation_flags
    };
    let owned_command_line: Option<Vec<u16>> = if inject && !command_line.is_null() {
        let line = crate::wide_string(command_line);
        if line.to_ascii_lowercase().contains("--locale") {
            None
        } else {
            let locale = crate::configured_locale().unwrap_or_else(|| "zh_CN".to_string());
            Some(wide_nul(&format!("{line} --locale {locale}")))
        }
    } else {
        None
    };
    let effective_command_line = owned_command_line
        .as_ref()
        .map(|value| value.as_ptr() as *mut u16)
        .unwrap_or(command_line);
    let result = original(
        application,
        effective_command_line,
        process_attributes,
        thread_attributes,
        inherit_handles,
        actual_flags,
        environment,
        current_directory,
        startup_info,
        process_information,
    );
    if result == 0 || !inject || process_information.is_null() {
        return result;
    }
    let process_id = (*process_information).dwProcessId;
    if let Some(hook) = HOOK_PATH.get() {
        match inject_process(process_id, hook) {
            Ok(()) => crate::log(&format!("inject_child target={} pid={process_id}", target)),
            Err(error) => crate::log(&format!(
                "inject_child_failed target={} pid={process_id} error={error}",
                target
            )),
        }
    }
    if !caller_suspended {
        let thread = (*process_information).hThread;
        if !thread.is_null() {
            ResumeThread(thread);
        }
    }
    result
}

fn wants_injection(target: &str) -> bool {
    let name = file_name(target).to_ascii_lowercase();
    CHILD_ALLOWLIST.contains(&name.as_str())
}

fn target_name(application: *const u16, command_line: *const u16) -> String {
    if !application.is_null() {
        return unsafe { crate::wide_string(application) };
    }
    if command_line.is_null() {
        return String::new();
    }
    let line = unsafe { crate::wide_string(command_line) };
    parse_command_line_exe(&line)
}

fn parse_command_line_exe(line: &str) -> String {
    let trimmed = line.trim_start();
    if let Some(rest) = trimmed.strip_prefix('"') {
        return rest.split('"').next().unwrap_or(rest).to_string();
    }
    trimmed
        .split_whitespace()
        .next()
        .unwrap_or(trimmed)
        .to_string()
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

unsafe fn inject_process(process_id: u32, dll: &Path) -> Result<(), String> {
    let process = OpenProcess(
        PROCESS_CREATE_THREAD | PROCESS_QUERY_INFORMATION | PROCESS_VM_OPERATION | PROCESS_VM_WRITE,
        0,
        process_id,
    );
    if process.is_null() {
        return Err(format!("OpenProcess: {}", std::io::Error::last_os_error()));
    }
    let result = inject_open_process(process, dll);
    CloseHandle(process);
    result
}

unsafe fn inject_open_process(process: HANDLE, dll: &Path) -> Result<(), String> {
    let path = wide_nul(&dll.display().to_string());
    let bytes = path.len() * std::mem::size_of::<u16>();
    let remote = VirtualAllocEx(
        process,
        std::ptr::null(),
        bytes,
        MEM_COMMIT | MEM_RESERVE,
        PAGE_READWRITE,
    );
    if remote.is_null() {
        return Err(format!(
            "VirtualAllocEx: {}",
            std::io::Error::last_os_error()
        ));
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
        return Err(format!(
            "WriteProcessMemory: {}",
            std::io::Error::last_os_error()
        ));
    }
    let kernel32_name = wide_nul("kernel32.dll");
    let kernel32 = GetModuleHandleW(kernel32_name.as_ptr());
    let load_library = GetProcAddress(kernel32, c"LoadLibraryW".as_ptr() as *const u8);
    let Some(load_library) = load_library else {
        VirtualFreeEx(process, remote, 0, MEM_RELEASE);
        return Err("GetProcAddress(LoadLibraryW)".to_string());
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
        return Err(format!(
            "CreateRemoteThread: {}",
            std::io::Error::last_os_error()
        ));
    }
    WaitForSingleObject(thread, INFINITE);
    let mut module = 0u32;
    GetExitCodeThread(thread, &mut module);
    CloseHandle(thread);
    VirtualFreeEx(process, remote, 0, MEM_RELEASE);
    if module == 0 {
        return Err("LoadLibraryW returned null".to_string());
    }
    Ok(())
}

fn wide_nul(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
