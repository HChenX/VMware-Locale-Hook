//! Keep the Hook alive when the Virtual Network Editor requests elevation.
//!
//! `vmnetcfg.exe` starts unelevated and later relaunches itself through
//! `ShellExecuteExW("runas", ...)`. The new process has a high-integrity token
//! that the already-hooked medium process cannot inject into. Redirect that
//! single elevation request to the installed launcher instead: UAC elevates
//! the launcher, which starts `vmnetcfg.exe` and injects the Hook before the
//! new editor reads its catalog.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use minhook::MinHook;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::SHELLEXECUTEINFOW;

type ShellExecuteExWFn = unsafe extern "system" fn(*mut SHELLEXECUTEINFOW) -> i32;

static ORIGINAL_SHELL_EXECUTE_EX_W: AtomicUsize = AtomicUsize::new(0);

pub unsafe fn install() -> usize {
    if ORIGINAL_SHELL_EXECUTE_EX_W.load(Ordering::Relaxed) != 0 {
        return 0;
    }
    if let Ok(original) = MinHook::create_hook_api(
        "shell32.dll",
        "ShellExecuteExW",
        shell_execute_ex_w as *mut c_void,
    ) {
        ORIGINAL_SHELL_EXECUTE_EX_W.store(original as usize, Ordering::Relaxed);
        return 1;
    }
    0
}

fn is_vmnetcfg_elevation(verb: &str, file: &str) -> bool {
    if !verb.eq_ignore_ascii_case("runas") {
        return false;
    }
    Path::new(file)
        .file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("vmnetcfg.exe"))
}

unsafe fn process_is_elevated() -> Option<bool> {
    let mut token = std::ptr::null_mut();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
        return None;
    }
    let mut elevation: TOKEN_ELEVATION = std::mem::zeroed();
    let mut returned = 0u32;
    let ok = GetTokenInformation(
        token,
        TokenElevation,
        &mut elevation as *mut TOKEN_ELEVATION as *mut c_void,
        std::mem::size_of::<TOKEN_ELEVATION>() as u32,
        &mut returned,
    );
    CloseHandle(token);
    if ok == 0 {
        None
    } else {
        Some(elevation.TokenIsElevated != 0)
    }
}

struct ElevationRedirect {
    launcher: Vec<u16>,
    parameters: Vec<u16>,
    directory: Vec<u16>,
    log: String,
}

fn active_state_path(hook_path: &Path) -> Option<PathBuf> {
    let primary = hook_path.with_file_name("vmlh-hook.json");
    if primary.is_file() {
        return Some(primary);
    }
    let fallback = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("VMwareLocaleHook")
        .join("hook.json");
    fallback.is_file().then_some(fallback)
}

fn quote_argument(value: &str) -> String {
    if !value.is_empty() && !value.chars().any(|ch| ch.is_whitespace() || ch == '"') {
        return value.to_string();
    }
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    let mut backslashes = 0usize;
    for ch in value.chars() {
        match ch {
            '\\' => {
                backslashes += 1;
            }
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            _ => {
                quoted.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                quoted.push(ch);
            }
        }
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes * 2));
    quoted.push('"');
    quoted
}

fn redirect_parameters(original_parameters: &str, state_path: &Path) -> String {
    let state = quote_argument(&state_path.to_string_lossy());
    let mut parameters = format!("--vmnetcfg --state-file {state}");
    if !original_parameters.trim().is_empty() {
        parameters.push(' ');
        parameters.push_str(original_parameters);
    }
    parameters
}

unsafe fn prepare_redirect(info: &SHELLEXECUTEINFOW) -> Option<ElevationRedirect> {
    if process_is_elevated() != Some(false) {
        return None;
    }
    let verb = crate::wide_string(info.lpVerb);
    let file = crate::wide_string(info.lpFile);
    if !is_vmnetcfg_elevation(&verb, &file) {
        return None;
    }
    let hook_path = crate::child::hook_path()?;
    let runner_name = if cfg!(target_pointer_width = "32") {
        "vmlh-run32.exe"
    } else {
        "vmlh-run.exe"
    };
    let launcher = hook_path.with_file_name(runner_name);
    if !launcher.is_file() {
        crate::log(&format!(
            "elevate_redirect_unavailable launcher={}",
            launcher.display()
        ));
        return None;
    }
    let Some(state_path) = active_state_path(hook_path) else {
        crate::log(&format!(
            "elevate_redirect_unavailable reason=launch_state hook={}",
            hook_path.display()
        ));
        return None;
    };
    let original_parameters = crate::wide_string(info.lpParameters);
    let parameters = redirect_parameters(&original_parameters, &state_path);
    let directory = launcher.parent().unwrap_or_else(|| Path::new("."));
    let log = format!(
        "elevate_redirect verb={verb:?} file={file:?} original_params={original_parameters:?} launcher={} state_file={}",
        launcher.display(),
        state_path.display()
    );
    Some(ElevationRedirect {
        launcher: crate::font_util::wide_nul(&launcher.to_string_lossy()),
        parameters: crate::font_util::wide_nul(&parameters),
        directory: crate::font_util::wide_nul(&directory.to_string_lossy()),
        log,
    })
}

unsafe extern "system" fn shell_execute_ex_w(info: *mut SHELLEXECUTEINFOW) -> i32 {
    let address = ORIGINAL_SHELL_EXECUTE_EX_W.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: ShellExecuteExWFn = std::mem::transmute(address);
    if info.is_null() || process_is_elevated() != Some(false) {
        return original(info);
    }
    let redirect = match prepare_redirect(&*info) {
        Some(redirect) => redirect,
        None => return original(info),
    };
    let entry = &mut *info;
    let saved_file = entry.lpFile;
    let saved_parameters = entry.lpParameters;
    let saved_directory = entry.lpDirectory;
    entry.lpFile = redirect.launcher.as_ptr();
    entry.lpParameters = redirect.parameters.as_ptr();
    entry.lpDirectory = redirect.directory.as_ptr();
    crate::log(&redirect.log);
    let result = original(info);
    let error = std::io::Error::last_os_error();
    (*info).lpFile = saved_file;
    (*info).lpParameters = saved_parameters;
    (*info).lpDirectory = saved_directory;
    crate::log(&format!(
        "elevate_redirect_result ok={} error={error}",
        result != 0
    ));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_vmnetcfg_runas_requests_are_redirected() {
        assert!(is_vmnetcfg_elevation(
            "runas",
            r"C:\Program Files\VMware\VMware Workstation\vmnetcfg.exe"
        ));
        assert!(is_vmnetcfg_elevation("RUNAS", "vmnetcfg.exe"));
        assert!(!is_vmnetcfg_elevation("open", "vmnetcfg.exe"));
        assert!(!is_vmnetcfg_elevation(
            "runas",
            r"C:\Program Files\VMware\VMware Workstation\vmware.exe"
        ));
    }

    #[test]
    fn redirect_forwards_the_active_launch_state_file() {
        let state =
            Path::new(r"C:\Users\Wu Hao\AppData\Local\Programs\VMware Locale Hook\vmlh-hook.json");
        assert_eq!(
            redirect_parameters("", state),
            r#"--vmnetcfg --state-file "C:\Users\Wu Hao\AppData\Local\Programs\VMware Locale Hook\vmlh-hook.json""#
        );
        assert_eq!(
            redirect_parameters("--verbose", Path::new(r"C:\state.json")),
            r"--vmnetcfg --state-file C:\state.json --verbose"
        );
        assert_eq!(
            quote_argument(r"C:\path with space\"),
            r#""C:\path with space\\""#
        );
        assert_eq!(quote_argument(r#"a"b"#), r#""a\"b""#);
    }
}
