//! A control for the measurement: a small new program that does nothing but put itself in as a service, the way `WAY` says.
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use windows_service::service::{ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode, ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

const NAME: &str = "LumaControl";
const WAY: &str = env!("WAY");
const BUILD: &str = env!("BUILD");

define_windows_service!(entry, serve);

fn serve(_: Vec<OsString>) {
    let (stop, stopped) = std::sync::mpsc::channel();
    let handle = service_control_handler::register(NAME, move |control| match control {
        ServiceControl::Stop => {
            let _ = stop.send(());
            ServiceControlHandlerResult::NoError
        }
        _ => ServiceControlHandlerResult::NotImplemented,
    })
    .unwrap();
    let status = |current_state, controls_accepted| ServiceStatus { service_type: ServiceType::OWN_PROCESS, current_state, controls_accepted, exit_code: ServiceExitCode::Win32(0), checkpoint: 0, wait_hint: Duration::ZERO, process_id: None };
    handle.set_service_status(status(ServiceState::Running, ServiceControlAccept::STOP)).unwrap();
    let _ = stopped.recv();
    handle.set_service_status(status(ServiceState::Stopped, ServiceControlAccept::empty())).unwrap();
}

fn tool(name: &str, args: &[&str]) {
    let out = Command::new(PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join(name)).args(args).output().unwrap();
    println!("{name}: {} {}", out.status, String::from_utf8_lossy(&out.stdout).trim());
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("service") => service_dispatcher::start(NAME, entry).unwrap(),
        Some("setup") => {
            let program = PathBuf::from(std::env::var_os("ProgramFiles").unwrap()).join(NAME).join("ctl.exe");
            std::fs::create_dir_all(program.parent().unwrap()).unwrap();
            std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
            if WAY == "tools" {
                let line = format!("\"{}\" service", program.display());
                tool("sc.exe", &["create", NAME, "binPath=", &line, "start=", "auto"]);
                tool("sc.exe", &["failure", NAME, "reset=", "86400", "actions=", "restart/5000"]);
                tool("icacls.exe", &[&program.display().to_string(), "/reset", "/q"]);
                tool("netsh.exe", &["advfirewall", "firewall", "add", "rule", "name=LumaControl", "dir=in", "action=allow", "protocol=TCP", "localport=47999", "profile=private", &format!("program={}", program.display())]);
                tool("sc.exe", &["start", NAME]);
            } else {
                let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CREATE_SERVICE | ServiceManagerAccess::CONNECT).unwrap();
                let info = ServiceInfo {
                    name: NAME.into(),
                    display_name: NAME.into(),
                    service_type: ServiceType::OWN_PROCESS,
                    start_type: ServiceStartType::AutoStart,
                    error_control: ServiceErrorControl::Normal,
                    executable_path: program,
                    launch_arguments: vec!["service".into()],
                    dependencies: vec![],
                    account_name: None,
                    account_password: None,
                };
                let service = manager.create_service(&info, ServiceAccess::START).unwrap();
                match service.start::<&str>(&[]) {
                    Ok(()) => println!("started ({BUILD})"),
                    Err(e) => println!("start: {e:?}"),
                }
            }
        }
        _ => println!("{WAY} {BUILD}"),
    }
}
