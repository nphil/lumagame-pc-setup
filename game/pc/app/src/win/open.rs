//! `lumapc open`: the app's window on this PC, already in. It is Edge without its bars, with a profile of
//! its own that accepts the PC's certificate by its key.

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::pipe::{self, OWNER_PIPE};
use super::sys;
use crate::helper::Job;
use crate::http::PORT;
use crate::store::log;

const NOT_ANSWERING: &str = "LumaGame on this PC does not answer: its services are not running.";

fn edge() -> Option<PathBuf> {
    let path = PathBuf::from(sys::registry_text(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe", "")?.trim_matches('"'));
    path.is_file().then_some(path)
}

/// The window, ready to be started: its code is made and its command line put together.
fn window() -> Result<Command, &'static str> {
    // The helper answers the pipe; the page comes from the other service.
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)), Duration::from_secs(3)).map_err(|_| NOT_ANSWERING)?;
    let answer = pipe::ask(OWNER_PIPE, &Job::Code {}).map_err(|why| {
        log(&why);
        NOT_ANSWERING
    })?;
    let (Some(code), Some(key)) = (answer["code"].as_str(), answer["key"].as_str()) else { return Err(NOT_ANSWERING) };
    let local = std::env::var_os("LOCALAPPDATA").ok_or("Windows does not say where this account keeps its files.")?;
    let profile = PathBuf::from(local).join("LumaGame").join("window");
    let mut own_profile = std::ffi::OsString::from("--user-data-dir=");
    own_profile.push(profile);
    let mut window = Command::new(edge().ok_or("LumaGame's window needs Microsoft Edge, which is not on this PC.")?);
    window
        .arg(format!("--app=https://localhost:{PORT}/first/{code}"))
        .arg(own_profile)
        // Exactly this key is accepted, and only in a profile of its own.
        .arg(format!("--ignore-certificate-errors-spki-list={key}"))
        // Without it Edge puts a bar over the page that warns of the flag above.
        .arg("--test-type")
        .args(["--no-first-run", "--no-default-browser-check", "--window-size=1280,800"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(window)
}

pub fn open() {
    let started = window().and_then(|mut window| window.spawn().map(drop).map_err(|_| "Microsoft Edge did not start."));
    if let Err(sentence) = started {
        sys::say(sentence);
    }
}

/// `open --print`, for the rehearsal on a machine without a desktop: what would be started, one part a line.
pub fn print() -> Result<(), String> {
    let window = window()?;
    println!("{}", window.get_program().to_string_lossy());
    for part in window.get_args() {
        println!("{}", part.to_string_lossy());
    }
    Ok(())
}
