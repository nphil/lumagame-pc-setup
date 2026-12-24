//! What the helper's jobs touch on the real PC.

use std::any::Any;
use std::ffi::c_void;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS};

use super::player::SignedIn;
use super::{nvapi, sys};
use crate::helper::update::net;
use crate::helper::{Player, System, loopback};
use crate::store::log;

/// The account games are played in (docs/lumagame/pc-setup.md).
const PLAYER: &str = "Game";

pub fn program_data() -> PathBuf {
    std::env::var_os("ProgramData").map_or_else(|| r"C:\ProgramData".into(), PathBuf::from)
}

pub fn games_folder() -> PathBuf {
    program_data().join("LumaGame")
}

fn windows_folder(variable: &str, otherwise: &str) -> PathBuf {
    std::env::var_os(variable).map_or_else(|| otherwise.into(), PathBuf::from)
}

/// Keeps the PC awake for the thread that made it, until dropped on that thread.
struct Awake;

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: flags only.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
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

    fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
        net::open(url)
    }

    fn free_space(&self, folder: &Path) -> Option<u64> {
        let folder = sys::wide(folder);
        let mut free = 0;
        // SAFETY: the path is NUL-terminated; only the first number is asked for.
        (unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, null_mut(), null_mut()) } != 0).then_some(free)
    }

    fn scan(&self, file: &Path) -> Result<(), String> {
        let defender = windows_folder("ProgramFiles", r"C:\Program Files").join(r"Windows Defender\MpCmdRun.exe");
        if !defender.is_file() {
            return Ok(());
        }
        let out = Command::new(defender)
            .args(["-Scan", "-ScanType", "3", "-File"])
            .arg(file)
            .arg("-DisableRemediation")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Windows Defender did not start: {e}."))?;
        if out.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&out.stdout);
        // Where Defender is switched off, the scan itself fails and there is nothing to go by.
        if said.contains("Failed with hr") && !said.contains("Threat") && !said.contains("found ") {
            log(&format!("Windows Defender could not look at the download: {}", said.trim()));
            return Ok(());
        }
        Err("Windows Defender did not pass the download.".into())
    }

    fn keep_awake(&self) -> Box<dyn Any> {
        // SAFETY: flags only.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Box::new(Awake)
    }

    fn playing(&self) -> bool {
        // SAFETY: the snapshot is closed by `Handle`; the entry says its own size, and its name is NUL-terminated.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return false;
            }
            let snapshot = sys::Handle(snapshot);
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut there = Process32FirstW(snapshot.0, &mut entry);
            while there != 0 {
                let name = sys::text(entry.szExeFile.as_ptr());
                if ["play.exe", "longshot-game.exe"].iter().any(|game| name.eq_ignore_ascii_case(game)) {
                    return true;
                }
                there = Process32NextW(snapshot.0, &mut entry);
            }
            false
        }
    }

    fn unzip(&self, zip: &Path, member: &str, into: &Path) -> Result<(), String> {
        let tar = windows_folder("SystemRoot", r"C:\Windows").join(r"System32\tar.exe");
        let done = Command::new(tar).arg("-xf").arg(zip).arg("-C").arg(into).arg(member).creation_flags(CREATE_NO_WINDOW).status();
        if done.is_ok_and(|s| s.success()) { Ok(()) } else { Err("The download could not be unpacked.".into()) }
    }

    fn player(&self) -> Result<Box<dyn Player>, String> {
        let signed_in = SignedIn::of(PLAYER).ok_or_else(|| format!("Sign in as {PLAYER} on the PC first: the game is built in that account."))?;
        Ok(Box::new(signed_in))
    }

    fn program(&self) -> io::Result<PathBuf> {
        std::env::current_exe()
    }

    fn replace(&self, now: &Path) -> Result<(), String> {
        let mut put = Command::new(now);
        put.arg("put").creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        if let Some(folder) = now.parent() {
            put.current_dir(folder);
        }
        put.spawn().map(drop).map_err(|e| format!("The new version could not be started: {e}."))
    }
}
