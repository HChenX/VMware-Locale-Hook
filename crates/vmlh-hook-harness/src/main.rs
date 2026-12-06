use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetFileAttributesW, ReadFile, FILE_SHARE_READ, OPEN_EXISTING,
};
use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

fn main() -> std::process::ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let Some(path) = arguments.next() else {
        eprintln!("usage: vmlh-hook-harness <path-under-messages>");
        return std::process::ExitCode::from(2);
    };
    let path = wide(&path);

    if let Some(hook) = std::env::var_os("VMLH_HOOK_DLL") {
        let hook = wide(&hook);
        let module = unsafe { LoadLibraryW(hook.as_ptr()) };
        if module.is_null() {
            eprintln!("failed to load hook: {}", std::io::Error::last_os_error());
            return std::process::ExitCode::from(3);
        }
    }

    let attributes = unsafe { GetFileAttributesW(path.as_ptr()) };
    println!("attributes=0x{attributes:08X}");

    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle.is_null() {
        eprintln!("open failed: {}", std::io::Error::last_os_error());
        return std::process::ExitCode::from(4);
    }
    let mut buffer = vec![0u8; 4096];
    let mut read = 0u32;
    let ok = unsafe {
        ReadFile(
            handle,
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            &mut read,
            std::ptr::null_mut(),
        )
    };
    unsafe { CloseHandle(handle) };
    if ok == 0 {
        eprintln!("read failed: {}", std::io::Error::last_os_error());
        return std::process::ExitCode::from(5);
    }
    println!("bytes={read}");
    let text = String::from_utf8_lossy(&buffer[..read as usize]);
    println!("head={}", text.lines().next().unwrap_or(""));
    std::process::ExitCode::SUCCESS
}
