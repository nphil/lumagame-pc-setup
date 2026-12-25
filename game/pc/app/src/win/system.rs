//! What the helper's jobs touch on the real PC.

use std::any::Any;
use std::ffi::c_void;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetFileVersionInfoSizeW, GetFileVersionInfoW, GetVolumeInformationW, VS_FIXEDFILEINFO, VerQueryValueW};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, GetProcessIoCounters, IO_COUNTERS, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use super::player::{self, SignedIn};
use super::{nvapi, sys};
use crate::helper::update::net;
use crate::helper::{Client, Player, System, loopback};
use crate::shelf::Drive;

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

/// What `pick` makes of the first running program it takes, by its file's name and process id.
fn processes<T>(mut pick: impl FnMut(&str, u32) -> Option<T>) -> Option<T> {
    // SAFETY: the snapshot is closed by `Handle`; the entry says its own size, and its name is NUL-terminated.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let snapshot = sys::Handle(snapshot);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut there = Process32FirstW(snapshot.0, &mut entry);
        while there != 0 {
            if let Some(found) = pick(&sys::text(entry.szExeFile.as_ptr()), entry.th32ProcessID) {
                return Some(found);
            }
            there = Process32NextW(snapshot.0, &mut entry);
        }
        None
    }
}

/// The Steam in the player's session. One is enough, whatever others run.
fn players_steam() -> Option<u32> {
    let player = player::session_of(PLAYER)?;
    processes(|name, id| {
        if !name.eq_ignore_ascii_case("steam.exe") {
            return None;
        }
        let mut session = 0;
        // SAFETY: the number is written only when the call succeeds.
        let known = unsafe { ProcessIdToSessionId(id, &mut session) } != 0;
        (known && session == player).then_some(id)
    })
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

    fn steam(&self) -> Option<PathBuf> {
        let folder = PathBuf::from(sys::registry_text(r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath")?);
        folder.join("steam.exe").is_file().then_some(folder)
    }

    fn steam_client(&self) -> Client {
        if players_steam().is_some() {
            return Client::Open;
        }
        processes(|name, _| name.eq_ignore_ascii_case("steam.exe").then_some(Client::Elsewhere)).unwrap_or_default()
    }

    fn steam_moved(&self) -> (u64, u64) {
        let Some(id) = players_steam() else { return (0, 0) };
        // SAFETY: the handle is closed by `Handle`; the counters are numbers, and read only when the call succeeds.
        unsafe {
            let steam = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            if steam.is_null() {
                return (0, 0);
            }
            let steam = sys::Handle(steam);
            let mut moved: IO_COUNTERS = std::mem::zeroed();
            if GetProcessIoCounters(steam.0, &mut moved) == 0 {
                return (0, 0);
            }
            (moved.WriteTransferCount, moved.ReadTransferCount + moved.WriteTransferCount + moved.OtherTransferCount)
        }
    }

    fn volume(&self, folder: &Path) -> Option<Drive> {
        let text = folder.to_string_lossy();
        let letter = text.chars().next().filter(|c| c.is_ascii_alphabetic() && text.get(1..2) == Some(":"))?.to_ascii_uppercase();
        let root = sys::wide(format!(r"{letter}:\"));
        let (mut free, mut size) = (0, 0);
        // SAFETY: the path is NUL-terminated; the third number is not asked for.
        if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut size, null_mut()) } == 0 {
            return None;
        }
        let mut label = [0u16; 261];
        // SAFETY: the buffer is as long as said, and what is not asked for is null.
        let named = unsafe { GetVolumeInformationW(root.as_ptr(), label.as_mut_ptr(), label.len() as u32, null_mut(), null_mut(), null_mut(), null_mut(), 0) } != 0;
        // SAFETY: the call NUL-terminates what it writes, and the buffer began as zeroes.
        let name = if named { unsafe { sys::text(label.as_ptr()) } } else { String::new() };
        Some(Drive { id: letter.to_string(), name, free, size, takes: false })
    }

    fn keep_awake(&self) -> Box<dyn Any> {
        // SAFETY: flags only.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Box::new(Awake)
    }

    fn playing(&self) -> bool {
        processes(|name, _| ["play.exe", "longshot-game.exe"].iter().any(|game| name.eq_ignore_ascii_case(game)).then_some(())).is_some()
    }

    fn unzip(&self, zip: &Path, member: &str, into: &Path) -> Result<(), String> {
        let tar = windows_folder("SystemRoot", r"C:\Windows").join(r"System32\tar.exe");
        let done = Command::new(tar).arg("-xf").arg(zip).arg("-C").arg(into).arg(member).creation_flags(CREATE_NO_WINDOW).status();
        if done.is_ok_and(|s| s.success()) { Ok(()) } else { Err("The download could not be unpacked.".into()) }
    }

    fn player(&self) -> Result<Box<dyn Player>, String> {
        let signed_in = SignedIn::of(PLAYER).ok_or_else(|| format!("Sign in as {PLAYER} on the PC first."))?;
        Ok(Box::new(signed_in))
    }

    fn program(&self) -> io::Result<PathBuf> {
        std::env::current_exe()
    }

    fn replace(&self, now: &Path) -> Result<(), String> {
        let cannot = |e: io::Error| format!("The new version could not be started: {e}.");
        let folder = now.parent().ok_or("This program has no folder.")?;
        // setup.ps1 wrote it beside the program, where only administrators write.
        let script = self.program().map_err(cannot)?.with_file_name("swap.ps1");
        let shell = windows_folder("SystemRoot", r"C:\Windows").join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut swap = Command::new(shell);
        swap.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-File"]).arg(script).arg("-Update").arg(folder);
        swap.current_dir(folder).creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        swap.spawn().map(drop).map_err(cannot)
    }
}
