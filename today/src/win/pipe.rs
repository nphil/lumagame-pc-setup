//! The helper's named pipes. Each takes one job a connection and answers it; no program on another machine
//! can open them.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::ptr::null_mut;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;
use windows_sys::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, PeekNamedPipe,
};

use super::sys;
use crate::helper::{Helper, Job, Jobs, MAX_REQUEST, Pipe, System, ask_over, pipe_security, read_frame, write_frame};
use crate::store::log;

pub const SERVICE_PIPE: &str = r"\\.\pipe\LumaGamePC-helper";
pub const OWNER_PIPE: &str = r"\\.\pipe\LumaGamePC-code";
const SYSTEM_SID: &str = "S-1-5-18";
/// Read and write, without the right to add a pipe of the same name (which `GENERIC_WRITE` would include).
const ACCESS: u32 = 0x0012_019b;
const PATIENCE: Duration = Duration::from_secs(5);

fn create(name: &str, security: &sys::Security, first: bool) -> io::Result<File> {
    let name = sys::wide(name);
    let attributes = security.attributes();
    let open = PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
    // SAFETY: the name is NUL-terminated and the security outlives the call.
    let handle = unsafe { CreateNamedPipeW(name.as_ptr(), open, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 8, 65536, MAX_REQUEST as u32, 0, &attributes) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle that nothing else owns.
    Ok(unsafe { File::from_raw_handle(handle) })
}

/// Waits for `length` bytes to be there, so that a caller who sends nothing does not hold a thread.
fn arrived(pipe: &File, length: usize, until: Instant) -> io::Result<()> {
    loop {
        let mut there = 0;
        // SAFETY: the handle is open; only the count of bytes is asked for.
        if unsafe { PeekNamedPipe(pipe.as_raw_handle(), null_mut(), 0, null_mut(), &mut there, null_mut()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if there as usize >= length {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn one<S: System>(mut pipe: &File, which: Pipe, jobs: &Jobs<S>) -> io::Result<()> {
    let until = Instant::now() + PATIENCE;
    arrived(pipe, 4, until)?;
    let mut length = [0; 4];
    io::Read::read_exact(&mut pipe, &mut length)?;
    let whole = u32::from_le_bytes(length) as usize;
    if whole > MAX_REQUEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    arrived(pipe, whole, until)?;
    let request = read_frame(&mut io::Read::chain(&length[..], pipe), MAX_REQUEST)?;
    write_frame(&mut pipe, &jobs.answer(which, &request))?;
    // Returns once the caller has read the answer.
    pipe.sync_all()
}

/// Answers on one pipe for as long as the program runs. `others` are the SIDs that may call, besides the
/// system.
pub fn serve<S: System + 'static>(name: &'static str, which: Pipe, others: Vec<String>, jobs: Arc<Jobs<S>>) -> io::Result<std::thread::JoinHandle<()>> {
    let security = sys::Security::new(&pipe_security(&others.iter().map(String::as_str).collect::<Vec<_>>()))?;
    // The first instance fails when some other program has made a pipe of this name already.
    let mut next = create(name, &security, true)?;
    Ok(std::thread::spawn(move || {
        loop {
            // SAFETY: the handle is an open pipe; the call blocks until somebody connects.
            let connected = unsafe { ConnectNamedPipe(next.as_raw_handle(), null_mut()) } != 0
                || io::Error::last_os_error().raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32);
            // The next one exists before this one is served, so that the name is never free.
            let following = loop {
                match create(name, &security, false) {
                    Ok(pipe) => break pipe,
                    Err(e) => {
                        if e.raw_os_error() != Some(ERROR_PIPE_BUSY as i32) {
                            log(&format!("the pipe cannot be made: {e}"));
                        }
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            };
            let pipe = std::mem::replace(&mut next, following);
            if !connected {
                continue;
            }
            let jobs = jobs.clone();
            std::thread::spawn(move || {
                if let Err(e) = one(&pipe, which, &jobs) {
                    log(&format!("a call broke off: {e}"));
                }
                // SAFETY: the handle is open until `pipe` is dropped.
                unsafe { DisconnectNamedPipe(pipe.as_raw_handle()) };
            });
        }
    }))
}

/// Opens a pipe of the helper, and makes sure it is the helper's: another program could make one of the same
/// name while the helper does not run.
fn open(name: &str) -> io::Result<File> {
    let until = Instant::now() + PATIENCE;
    let pipe = loop {
        match OpenOptions::new().access_mode(ACCESS).security_qos_flags(SECURITY_IDENTIFICATION).open(name) {
            Ok(pipe) => break pipe,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e),
        }
    };
    if sys::owner_of(pipe.as_raw_handle())? != SYSTEM_SID {
        return Err(io::Error::other("the pipe is not the system's"));
    }
    Ok(pipe)
}

pub fn ask(name: &str, job: &Job) -> Result<Value, String> {
    let mut pipe = open(name).map_err(|e| format!("The part of LumaGame that changes things does not answer: {e}."))?;
    ask_over(&mut pipe, job)
}

/// The helper as the service reaches it.
pub struct PipeHelper;

impl Helper for PipeHelper {
    fn ask(&self, job: &Job) -> Result<Value, String> {
        ask(SERVICE_PIPE, job)
    }
}
