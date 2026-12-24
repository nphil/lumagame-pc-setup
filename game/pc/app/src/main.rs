//! LumaGame on the PC (docs/lumagame/pc-app.md): one program, run as the service that serves the page, as the
//! helper with the system's rights, both at once in a console for working on it, or to open the app's window.

// A click on the app's icon must not flash a console; the commands that print attach to the caller's.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod api;
#[cfg(test)]
mod api_tests;
mod app;
mod auth;
#[cfg(any(test, not(windows)))]
mod fake;
mod helper;
mod http;
mod mcp;
mod page;
mod parts;
mod sample;
mod store;
mod types;
mod versions;
#[cfg(windows)]
mod win;

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use tokio::sync::watch;

use crate::app::App;
use crate::helper::Job;

/// The build's number: the forge's workflow counts its runs.
pub const VERSION: &str = match option_env!("LUMAPC_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

const USAGE: &str = "lumapc open | setup [--name <hostname>]... | remove | code | run | service | helper";

/// Serves the app on `addresses` until told to stop.
fn host(app: Arc<App>, folder: &Path, port: u16, addresses: &[IpAddr], stop: watch::Receiver<bool>) -> Result<(), String> {
    let (certificate, tls) = http::certificate(folder, app.names())?;
    store::log(&format!("certificate {}", http::fingerprint(&certificate)));
    let bind = |port: u16| {
        let mut listeners = Vec::new();
        for &address in addresses {
            match TcpListener::bind(SocketAddr::new(address, port)) {
                Ok(listener) => listeners.push(listener),
                // Where one socket serves both kinds of address, the second cannot be bound and is not needed.
                Err(e) if !listeners.is_empty() => store::log(&format!("not also on {address}: {e}")),
                Err(e) => return Err(format!("Port {port} cannot be used: {e}.")),
            }
        }
        Ok(listeners)
    };
    let page = bind(port)?;
    // The TV's port follows the page's. The page is served also when that one is taken.
    let tv = bind(port.wrapping_add(http::TV_PORT - http::PORT)).unwrap_or_else(|why| {
        store::log(&why);
        Vec::new()
    });
    sample::start(app.clone());
    sample::start_daily(app.clone());
    sample::start_updates(app.clone());
    let served = http::serve(app.clone(), page, tv, tls, stop).map_err(|e| format!("The server broke off: {e}."));
    app.watch.stop();
    served
}

/// Both halves in this console, on this computer alone. `LUMAPC_PORT` and `LUMAPC_STATE` change the port and
/// where the files go.
fn run() -> Result<(), String> {
    let port = match std::env::var("LUMAPC_PORT") {
        Ok(port) => port.parse().map_err(|_| "LUMAPC_PORT is not a port.".to_string())?,
        Err(_) => http::PORT,
    };
    let folder = std::env::var_os("LUMAPC_STATE").map_or_else(|| std::env::temp_dir().join("lumapc-dev"), PathBuf::from);
    #[cfg(not(windows))]
    let (app, state) = (fake::app(&folder).map_err(|e| e.to_string())?, folder.join("pc"));
    #[cfg(windows)]
    let (app, state) = {
        let private = folder.join("helper");
        let helper = helper::Jobs::new(win::system::WinSystem);
        let app = App::new(folder.clone(), private, Box::new(win::machine::WinMachine::default()), Box::new(helper), Box::new(versions::Web::default()));
        (app, folder.clone())
    };
    let code = app.helper.ask(&Job::Code {})?;
    println!("Files in {}", folder.display());
    println!("Open within two minutes, once: https://127.0.0.1:{port}/first/{}", code["code"].as_str().unwrap_or(""));
    let (_stop, stopped) = watch::channel(false);
    host(app, &state, port, &[IpAddr::V4(Ipv4Addr::LOCALHOST)], stopped)
}

#[cfg(windows)]
fn windows(command: &str, arguments: &[String]) -> Result<(), String> {
    use crate::app::Machine;
    use win::service::{Role, run as service};
    let computer = || win::machine::WinMachine::default().name();
    match command {
        "open" if arguments == ["--print"] => win::open::print(),
        "open" => {
            win::open::open();
            Ok(())
        }
        "service" => service(Role::Service),
        "helper" => service(Role::Helper),
        "setup" => win::setup::setup(&computer(), &app::names_from(arguments)?),
        // Only the helper starts this, from its own folder (helper/update/lumagame.rs).
        "put" => win::setup::put(),
        "remove" => win::setup::remove(),
        _ => win::setup::code(&computer()),
    }
}

#[cfg(not(windows))]
fn windows(command: &str, _: &[String]) -> Result<(), String> {
    Err(format!("`lumapc {command}` works only on Windows. `lumapc run` works here."))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let command = arguments.first().map_or("", String::as_str);
    #[cfg(windows)]
    if !matches!(command, "open" | "service" | "helper") || arguments.get(1).is_some_and(|a| a == "--print") {
        win::sys::use_parents_console();
    }
    let result = match command {
        "run" => run(),
        "open" | "service" | "helper" | "setup" | "remove" | "code" | "put" => windows(command, &arguments[1..]),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
