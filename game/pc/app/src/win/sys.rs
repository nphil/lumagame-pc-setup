//! Thin wrappers around the Windows calls used in more than one place.

use std::ffi::{OsStr, c_void};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetTokenInformation, LookupAccountNameW, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, SID_NAME_USE, SetFileSecurityW, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW};

pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Writes to the console of whoever started the program, which has none of its own. Output that is piped or
/// captured already goes where it should and stays there.
pub fn use_parents_console() {
    // SAFETY: handles are only read and put back.
    unsafe {
        let had = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| (which, GetStdHandle(which)));
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        for (which, handle) in had {
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                SetStdHandle(which, handle);
            }
        }
    }
}

/// A box with one sentence, for what was started by a click and has nowhere else to say it.
pub fn say(sentence: &str) {
    let (text, title) = (wide(sentence), wide("LumaGame"));
    // SAFETY: two NUL-terminated strings that outlive the call.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND) };
}

/// The text at a pointer to a NUL-terminated UTF-16 string.
///
/// # Safety
/// `at` must point to such a string.
pub unsafe fn text(at: *const u16) -> String {
    let mut length = 0;
    // SAFETY: the caller promises a NUL at or before the end of the allocation.
    unsafe {
        while *at.add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(at, length))
    }
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

pub struct Handle(pub HANDLE);

// SAFETY: a kernel handle may be used from any thread.
unsafe impl Send for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is owned and closed once.
        unsafe { CloseHandle(self.0) };
    }
}

fn sid_text(sid: PSID) -> io::Result<String> {
    let mut at = null_mut();
    // SAFETY: `sid` is a valid SID; the string is freed with `LocalFree` below.
    unsafe {
        check(ConvertSidToStringSidW(sid, &mut at))?;
        let out = text(at);
        LocalFree(at.cast());
        Ok(out)
    }
}

/// The SID of an account, such as `NT SERVICE\LumaGamePC`.
pub fn sid_of(account: &str) -> io::Result<String> {
    let account = wide(account);
    let (mut sid, mut domain) = ([0u64; 16], [0u16; 256]);
    let (mut sid_size, mut domain_size) = (size_of_val(&sid) as u32, domain.len() as u32);
    let mut kind: SID_NAME_USE = 0;
    // SAFETY: the buffers are as large as said.
    unsafe {
        check(LookupAccountNameW(null(), account.as_ptr(), sid.as_mut_ptr().cast(), &mut sid_size, domain.as_mut_ptr(), &mut domain_size, &mut kind))?;
    }
    sid_text(sid.as_mut_ptr().cast())
}

/// The SID of the account this program runs as.
pub fn current_sid() -> io::Result<String> {
    let mut token = null_mut();
    // SAFETY: the pseudo handle of this process is always valid; the token is closed by `Handle`.
    unsafe { check(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token))? };
    let token = Handle(token);
    let mut buffer = [0u64; 32];
    let mut size = 0;
    // SAFETY: the buffer is aligned and as large as said; on success it starts with a `TOKEN_USER`.
    unsafe {
        check(GetTokenInformation(token.0, TokenUser, buffer.as_mut_ptr().cast(), size_of_val(&buffer) as u32, &mut size))?;
        sid_text((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

pub fn is_admin() -> bool {
    // SAFETY: no arguments.
    unsafe { IsUserAnAdmin() != 0 }
}

/// A security descriptor made from SDDL, for objects to be created with.
pub struct Security(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is only read once made.
unsafe impl Send for Security {}

impl Security {
    pub fn new(sddl: &str) -> io::Result<Security> {
        let sddl = wide(sddl);
        let mut descriptor = null_mut();
        // SAFETY: `sddl` is NUL-terminated; the descriptor is freed on drop.
        unsafe { check(ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut descriptor, null_mut()))? };
        Ok(Security(descriptor))
    }

    /// Borrowed from `self`, which must outlive its use.
    pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: self.0, bInheritHandle: 0 }
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion and freed once.
        unsafe { LocalFree(self.0.cast::<c_void>()) };
    }
}

pub fn only_for_this_account(path: &Path) -> io::Result<()> {
    let security = Security::new(&format!("D:P(A;;FA;;;{})", current_sid()?))?;
    let path = wide(path);
    // SAFETY: both pointers live for the call.
    unsafe { check(SetFileSecurityW(path.as_ptr(), DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, security.0)) }
}

/// The SID that owns a kernel object, such as a pipe.
pub fn owner_of(handle: HANDLE) -> io::Result<String> {
    let mut owner = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: `handle` is open; the descriptor holds `owner` and is freed after it is read.
    unsafe {
        let error = GetSecurityInfo(handle, SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, &mut owner, null_mut(), null_mut(), null_mut(), &mut descriptor);
        if error != 0 {
            return Err(io::Error::from_raw_os_error(error as i32));
        }
        let text = sid_text(owner);
        LocalFree(descriptor.cast());
        text
    }
}

/// A library of Windows' own, never one found beside the program.
pub fn library(name: &str) -> io::Result<HMODULE> {
    let name = wide(name);
    // SAFETY: the name is NUL-terminated.
    let module = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() { Err(io::Error::last_os_error()) } else { Ok(module) }
}

/// A function of a library, as `T`.
///
/// # Safety
/// `T` must be the function pointer type of the function named, which ends in a NUL byte.
pub unsafe fn function<T: Copy>(module: HMODULE, name: &str) -> io::Result<T> {
    debug_assert!(name.ends_with('\0') && size_of::<T>() == size_of::<usize>());
    // SAFETY: the name is NUL-terminated; the caller vouches for the type.
    unsafe {
        let found = GetProcAddress(module, name.as_ptr()).ok_or_else(io::Error::last_os_error)?;
        Ok(std::mem::transmute_copy(&found))
    }
}

/// A string of the machine's part of the registry.
pub fn registry_text(key: &str, value: &str) -> Option<String> {
    let (key, value) = (wide(key), wide(value));
    let mut buffer = [0u16; 256];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the buffer is as large as said and the call NUL-terminates what it writes.
    unsafe {
        (RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), buffer.as_mut_ptr().cast(), &mut size) == 0)
            .then(|| text(buffer.as_ptr()).trim().to_string())
    }
}
