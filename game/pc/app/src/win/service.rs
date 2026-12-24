//! The two Windows services: the same program, as the page's server or as the helper.

use std::ffi::OsString;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::sync::watch;
use windows_service::service::{ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};

use super::machine::WinMachine;
use super::pipe::{self, PipeHelper};
use super::system::{WinSystem, games_folder};
use crate::app::App;
use crate::helper::{Jobs, Pipe};
use crate::store::{self, log};
use crate::versions::Web;

pub const SERVICE: &str = "LumaGamePC";
pub const HELPER: &str = "LumaGamePCHelper";
pub const ACCOUNT: &str = r"NT SERVICE\LumaGamePC";

#[derive(Clone, Copy)]
pub enum Role {
    Service,
    Helper,
}

static ROLE: OnceLock<Role> = OnceLock::new();

define_windows_service!(entry, service_main);

/// Hands the process to Windows' service manager; returns when the service has stopped.
pub fn run(role: Role) -> Result<(), String> {
    let _ = ROLE.set(role);
    let name = match role {
        Role::Service => SERVICE,
        Role::Helper => HELPER,
    };
    service_dispatcher::start(name, entry).map_err(|e| format!("This is run by Windows' service manager, not by hand ({e})."))
}

fn service_main(_: Vec<OsString>) {
    let Some(&role) = ROLE.get() else { return };
    let (stop, stopped) = watch::channel(false);
    let name = match role {
        Role::Service => SERVICE,
        Role::Helper => HELPER,
    };
    let registered = service_control_handler::register(name, move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = stop.send(true);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    });
    let Ok(status) = registered else { return };
    let report = |state: ServiceState, code: u32| {
        let _ = status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running { ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN } else { ServiceControlAccept::empty() },
            exit_code: ServiceExitCode::Win32(code),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        });
    };
    report(ServiceState::Running, 0);
    let result = match role {
        Role::Service => serve(stopped),
        Role::Helper => help(stopped),
    };
    if let Err(why) = result {
        log(&why);
        // Ending without saying "stopped" makes the service manager start it again (setup's recovery).
        std::process::exit(1);
    }
    report(ServiceState::Stopped, 0);
}

fn serve(stop: watch::Receiver<bool>) -> Result<(), String> {
    let folder = games_folder().join("pc");
    store::log_to(folder.join("log.txt"));
    let app = App::new(folder.clone(), games_folder().join("helper"), Box::new(WinMachine::default()), Box::new(PipeHelper), Box::new(Web::default()));
    let everywhere = [IpAddr::V4(Ipv4Addr::UNSPECIFIED), IpAddr::V6(Ipv6Addr::UNSPECIFIED)];
    crate::host(app, &folder, crate::http::PORT, &everywhere, stop)
}

fn help(mut stop: watch::Receiver<bool>) -> Result<(), String> {
    let folder = games_folder().join("helper");
    store::log_to(folder.join("log.txt"));
    let fail = |e: std::io::Error| format!("The helper cannot listen: {e}.");
    let service = super::sys::sid_of(ACCOUNT).map_err(fail)?;
    // For the measurement only: the update's swap, started by this service as a press on Update would.
    let measure = folder.join("update").join("measure");
    if std::fs::remove_file(&measure).is_ok() {
        use crate::helper::System;
        if let Err(why) = WinSystem.replace(&folder.join("update").join("now.exe")) {
            log(&why);
        }
    }
    // Who may ask for the first code: administrators, and the account that set the app up.
    let mut owners = vec!["S-1-5-32-544".to_string()];
    owners.extend(std::fs::read_to_string(folder.join("owner.txt")).ok().map(|s| s.trim().to_string()).filter(|s| s.starts_with("S-1-") && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')));
    let jobs = Arc::new(Jobs::new(WinSystem));
    pipe::serve(pipe::SERVICE_PIPE, Pipe::Service, vec![service], jobs.clone()).map_err(fail)?;
    pipe::serve(pipe::OWNER_PIPE, Pipe::Owner, owners, jobs).map_err(fail)?;
    let runtime = tokio::runtime::Builder::new_current_thread().build().map_err(fail)?;
    runtime.block_on(async {
        let _ = stop.wait_for(|&stop| stop).await;
    });
    Ok(())
}
