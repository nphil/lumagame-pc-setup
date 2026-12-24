//! The account games are played in, while it is signed in: its token, for files to be touched with its rights and
//! programs to run in its session. Only the system may ask for that token.

use std::ffi::c_void;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::marker::PhantomData;
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0};
use windows_sys::Win32::Security::{ImpersonateLoggedOnUser, RevertToSelf};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::RemoteDesktop::{WTS_SESSION_INFOW, WTSActive, WTSEnumerateSessionsW, WTSFreeMemory, WTSQuerySessionInformationW, WTSQueryUserToken, WTSUserName};
use windows_sys::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION, ResumeThread,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};

use super::sys::{self, Handle};
use crate::helper::Player;

/// Longer than any build takes; what is still running then hangs.
const LONGEST: u32 = 90 * 60 * 1000;

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

pub struct SignedIn(Handle);

/// The session of `account`, the one at the screen before another.
pub(super) fn session_of(account: &str) -> Option<u32> {
    let mut sessions: *mut WTS_SESSION_INFOW = null_mut();
    let mut count = 0;
    // SAFETY: on success the list has `count` entries until it is freed below.
    unsafe {
        if WTSEnumerateSessionsW(null_mut(), 0, 1, &mut sessions, &mut count) == 0 {
            return None;
        }
        let list = std::slice::from_raw_parts(sessions, count as usize);
        let is = |id: u32| {
            let mut name = null_mut();
            let mut bytes = 0;
            if WTSQuerySessionInformationW(null_mut(), id, WTSUserName, &mut name, &mut bytes) == 0 {
                return false;
            }
            // A NUL-terminated string that is freed here.
            let is = sys::text(name).eq_ignore_ascii_case(account);
            WTSFreeMemory(name.cast());
            is
        };
        let found = list.iter().filter(|s| is(s.SessionId)).max_by_key(|s| s.State == WTSActive).map(|s| s.SessionId);
        WTSFreeMemory(sessions.cast());
        found
    }
}

impl SignedIn {
    pub fn of(account: &str) -> Option<SignedIn> {
        let session = session_of(account)?;
        let mut token: HANDLE = null_mut();
        // SAFETY: the token is closed by `Handle`.
        (unsafe { WTSQueryUserToken(session, &mut token) } != 0).then(|| SignedIn(Handle(token)))
    }

    /// The account's own environment with `more` over it, as `CreateProcessAsUserW` takes it.
    fn environment(&self, more: &[(String, String)]) -> io::Result<Vec<u16>> {
        let mut block: *mut c_void = null_mut();
        let mut all = Vec::new();
        // SAFETY: the block is NUL-terminated strings ended by an empty one, read before it is destroyed.
        unsafe {
            check(CreateEnvironmentBlock(&mut block, self.0.0, 0))?;
            let mut at = block.cast::<u16>();
            while *at != 0 {
                let entry = sys::text(at);
                at = at.add(entry.encode_utf16().count() + 1);
                let name = entry.get(1..).and_then(|rest| rest.find('=')).map_or("", |end| &entry[..=end]);
                if !more.iter().any(|(set, _)| set.eq_ignore_ascii_case(name)) {
                    all.extend(sys::wide(entry));
                }
            }
            DestroyEnvironmentBlock(block);
        }
        for (name, value) in more {
            all.extend(sys::wide(format!("{name}={value}")));
        }
        all.push(0);
        Ok(all)
    }
}

/// One argument as the C runtime reads it back.
fn quoted(argument: &str) -> String {
    if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
        return argument.to_string();
    }
    let mut out = String::from('"');
    let mut slashes = 0;
    for c in argument.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

/// Names the one handle a new process is given, of all that this process has open as inheritable.
struct Only<'a> {
    /// The attribute list, in words so that it is aligned.
    list: Vec<usize>,
    /// The list points at the handle.
    handle: PhantomData<&'a HANDLE>,
}

impl<'a> Only<'a> {
    fn new(handle: &'a HANDLE) -> io::Result<Only<'a>> {
        let mut bytes = 0;
        // SAFETY: without a list the call only says how large one for one attribute is.
        unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes) };
        let mut list = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        // SAFETY: the buffer is as large as asked for.
        check(unsafe { InitializeProcThreadAttributeList(list.as_mut_ptr().cast(), 1, 0, &mut bytes) })?;
        let mut only = Only { list, handle: PhantomData };
        // SAFETY: the value is one handle, which outlives the list.
        check(unsafe {
            UpdateProcThreadAttribute(
                only.list.as_mut_ptr().cast(),
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                (&raw const *handle).cast(),
                size_of::<HANDLE>(),
                null_mut(),
                null(),
            )
        })?;
        Ok(only)
    }
}

impl Drop for Only<'_> {
    fn drop(&mut self) {
        // SAFETY: the list was initialised and is deleted once.
        unsafe { DeleteProcThreadAttributeList(self.list.as_mut_ptr().cast()) }
    }
}

/// Ends the account's rights on this thread, however the work ends.
struct Reverts;

impl Drop for Reverts {
    fn drop(&mut self) {
        // SAFETY: no arguments. A thread that keeps another account's rights must not go on.
        if unsafe { RevertToSelf() } == 0 {
            std::process::abort();
        }
    }
}

impl Player for SignedIn {
    fn act(&self, work: &mut dyn FnMut() -> io::Result<()>) -> io::Result<()> {
        // SAFETY: the token is open.
        check(unsafe { ImpersonateLoggedOnUser(self.0.0) })?;
        let _reverts = Reverts;
        work()
    }

    fn start(&self, program: &Path, args: &[String]) -> io::Result<()> {
        let application = sys::wide(program);
        let mut command = quoted(&program.to_string_lossy());
        for argument in args {
            command.push(' ');
            command.push_str(&quoted(argument));
        }
        let mut command = sys::wide(command);
        let folder = program.parent().map(sys::wide);
        let environment = self.environment(&[])?;
        let mut desktop = sys::wide(r"winsta0\default");
        // SAFETY: zero is the empty value of both structures.
        let (mut startup, mut started): (STARTUPINFOW, PROCESS_INFORMATION) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        startup.lpDesktop = desktop.as_mut_ptr();
        // SAFETY: every string is NUL-terminated and outlives the call; no handle is inherited, and those in
        // `started` are closed below.
        check(unsafe {
            CreateProcessAsUserW(
                self.0.0,
                application.as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_UNICODE_ENVIRONMENT,
                environment.as_ptr().cast(),
                folder.as_ref().map_or(null(), |f| f.as_ptr()),
                &startup,
                &mut started,
            )
        })?;
        drop((Handle(started.hProcess), Handle(started.hThread)));
        Ok(())
    }

    fn run(&self, program: &Path, args: &[String], env: &[(String, String)], line: &mut dyn FnMut(&str)) -> io::Result<u32> {
        let (mut read, mut write) = (null_mut(), null_mut());
        // SAFETY: two new handles, each closed by its owner. Only the writing end is the child's.
        unsafe {
            check(CreatePipe(&mut read, &mut write, null(), 0))?;
        }
        // SAFETY: a new handle that nothing else owns.
        let read = unsafe { File::from_raw_handle(read) };
        let write = Handle(write);
        // SAFETY: the handle is open.
        check(unsafe { SetHandleInformation(write.0, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) })?;

        // SAFETY: a new job object, or null.
        let job = unsafe { CreateJobObjectW(null(), null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Handle(job);
        // SAFETY: an all-zero limit structure is one without limits.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the structure is the one the class names, with its size.
        check(unsafe { SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) })?;

        let application = sys::wide(program);
        let mut command = quoted(&program.to_string_lossy());
        for argument in args {
            command.push(' ');
            command.push_str(&quoted(argument));
        }
        let mut command = sys::wide(command);
        let folder = program.parent().map(sys::wide);
        let environment = self.environment(env)?;
        let mut desktop = sys::wide(r"winsta0\default");
        // SAFETY: zero is the empty value of both structures.
        let (mut startup, mut started): (STARTUPINFOEXW, PROCESS_INFORMATION) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.lpDesktop = desktop.as_mut_ptr();
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        (startup.StartupInfo.hStdOutput, startup.StartupInfo.hStdError) = (write.0, write.0);
        let mut only = Only::new(&write.0)?;
        startup.lpAttributeList = only.list.as_mut_ptr().cast();
        let flags = CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS | EXTENDED_STARTUPINFO_PRESENT;
        // SAFETY: every string is NUL-terminated and, like the attribute list, outlives the call; the handles in
        // `started` are closed below.
        check(unsafe {
            CreateProcessAsUserW(
                self.0.0,
                application.as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                1,
                flags,
                environment.as_ptr().cast(),
                folder.as_ref().map_or(null(), |f| f.as_ptr()),
                (&raw const startup).cast(),
                &mut started,
            )
        })?;
        let (process, thread) = (Handle(started.hProcess), Handle(started.hThread));
        drop(only);
        drop(write);
        // SAFETY: the process is suspended and in no job yet; a failure ends it before it has run.
        unsafe {
            if AssignProcessToJobObject(job.0, process.0) == 0 || ResumeThread(thread.0) == u32::MAX {
                let why = io::Error::last_os_error();
                TerminateProcess(process.0, 1);
                return Err(why);
            }
        }
        let (waited, ended) = (process.0 as usize, job.0 as usize);
        let in_time = std::thread::scope(|scope| {
            // What the program leaves running would hold the pipe open: all of it ends with the program.
            let watcher = scope.spawn(move || {
                // SAFETY: both handles outlive the scope.
                unsafe {
                    let in_time = WaitForSingleObject(waited as HANDLE, LONGEST) == WAIT_OBJECT_0;
                    TerminateJobObject(ended as HANDLE, 1);
                    in_time
                }
            });
            let mut reader = BufReader::new(&read);
            let mut said = Vec::new();
            while reader.read_until(b'\n', &mut said).is_ok_and(|n| n > 0) {
                line(String::from_utf8_lossy(&said).trim_end());
                said.clear();
            }
            watcher.join().unwrap_or(false)
        });
        if !in_time {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "it took too long"));
        }
        let mut code = 0;
        // SAFETY: the process handle is open.
        check(unsafe { GetExitCodeProcess(process.0, &mut code) })?;
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn an_argument_with_spaces_stays_one() {
        assert_eq!(quoted("--profile"), "--profile");
        assert_eq!(quoted(r"F:\Games\Switch 2\default"), r#""F:\Games\Switch 2\default""#);
        assert_eq!(quoted("a b\\"), "\"a b\\\\\"");
    }
}
