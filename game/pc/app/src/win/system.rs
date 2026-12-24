//! What the helper's jobs touch on the real PC.

use std::ffi::c_void;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};

use super::{nvapi, sys};
use crate::helper::{System, loopback};

/// The account games are played in (docs/lumagame/pc-setup.md).
const PLAYER: &str = "Game";

pub fn program_data() -> PathBuf {
    std::env::var_os("ProgramData").map_or_else(|| r"C:\ProgramData".into(), PathBuf::from)
}

pub fn games_folder() -> PathBuf {
    program_data().join("LumaGame")
}

pub struct WinSystem;

impl WinSystem {
    fn punktfunk_folder() -> PathBuf {
        program_data().join("punktfunk")
    }
}

impl System for WinSystem {
    fn punktfunk(&self, path: &str, limit: usize) -> Result<Vec<u8>, String> {
        loopback::get(&Self::punktfunk_folder(), path, limit)
    }

    fn punktfunk_log(&self) -> Option<String> {
        let mut file = std::fs::File::open(Self::punktfunk_folder().join("logs").join("host.log")).ok()?;
        let length = file.metadata().ok()?.len();
        file.seek(SeekFrom::Start(length.saturating_sub(64 * 1024))).ok()?;
        let mut tail = Vec::new();
        file.take(64 * 1024).read_to_end(&mut tail).ok()?;
        Some(String::from_utf8_lossy(&tail).into_owned())
    }

    fn sizes(&self) -> Option<String> {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let path = PathBuf::from(format!(r"{drive}\Users\{PLAYER}\AppData\Local\LumaGame\sizes.json"));
        // The file is the player's to write, so it is not trusted to be small.
        let mut text = String::new();
        std::fs::File::open(path).ok()?.take(1 << 20).read_to_string(&mut text).ok()?;
        Some(text)
    }

    fn games_folder(&self) -> PathBuf {
        games_folder()
    }

    fn private_folder(&self) -> PathBuf {
        games_folder().join("helper")
    }

    fn shader_store(&self, set: Option<bool>) -> Result<bool, String> {
        nvapi::shader_store(set)
    }

    fn file_version(&self, path: &Path) -> Option<String> {
        let path = sys::wide(path);
        // SAFETY: the buffer has the size the first call asked for; the fixed part is read from within it.
        unsafe {
            let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
            if size == 0 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
                return None;
            }
            let mut fixed: *mut c_void = null_mut();
            let mut length = 0;
            let root = sys::wide("\\");
            if VerQueryValueW(data.as_ptr().cast(), root.as_ptr(), &mut fixed, &mut length) == 0 || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
                return None;
            }
            let fixed = fixed.cast::<VS_FIXEDFILEINFO>().read_unaligned();
            let (ms, ls) = (fixed.dwFileVersionMS, fixed.dwFileVersionLS);
            let version = format!("{}.{}.{}", ms >> 16, ms & 0xffff, ls >> 16);
            (ms != 0 || ls != 0).then_some(version)
        }
    }
}
