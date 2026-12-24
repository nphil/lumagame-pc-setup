//! `lumapc setup` and `remove`: the services with their accounts, the folders and who may touch them, the
//! firewall rule. Running setup again puts everything right again.

use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::pipe::{self, OWNER_PIPE, SERVICE_PIPE};
use super::service::{ACCOUNT, HELPER, SERVICE};
use super::sys;
use super::system::games_folder;
use crate::app::add_names;
use crate::helper::Job;
use crate::http::{self, PORT, TV_PORT};

/// Beside the installed program, for its shortcut.
const ICON: &[u8] = include_bytes!("../../lumagame.ico");
/// A tool started from a program without a console would otherwise open a window of its own.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The firewall's rules: the page's port and the TV's.
const RULES: [(&str, u16); 2] = [("LumaGame PC", PORT), ("LumaGame PC TV", TV_PORT)];
const SYSTEM: &str = "*S-1-5-18";
const ADMINS: &str = "*S-1-5-32-544";
const USERS: &str = "*S-1-5-32-545";
const REPARSE_POINT: u32 = 0x400;

fn installed() -> PathBuf {
    let files = std::env::var_os("ProgramFiles").map_or_else(|| r"C:\Program Files".into(), PathBuf::from);
    files.join("LumaGame").join("pc").join("lumapc.exe")
}

/// One of Windows' own tools, never one found elsewhere.
fn tool(name: &str) -> Command {
    let root = std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), PathBuf::from);
    let mut command = Command::new(root.join("System32").join(name));
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

fn run(name: &str, args: &[&str]) -> Result<String, String> {
    let out = tool(name).args(args).output().map_err(|e| format!("{name} did not start: {e}"))?;
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() { Ok(said) } else { Err(format!("{name} {} failed: {}", args.join(" "), said.trim())) }
}

fn exists(service: &str) -> bool {
    run("sc.exe", &["query", service]).is_ok()
}

/// Stops a service and waits until it has.
fn stop(service: &str) -> Result<(), String> {
    if !exists(service) {
        return Ok(());
    }
    let _ = run("sc.exe", &["stop", service]);
    let until = Instant::now() + Duration::from_secs(30);
    // The state's number is the same in every language: 1 is stopped.
    while !run("sc.exe", &["query", service])?.lines().any(|l| l.contains("STATE") && l.split_whitespace().nth(2) == Some("1")) {
        if Instant::now() > until {
            return Err(format!("The service {service} does not stop."));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

/// A folder of the app, not a link somebody put in its place to have the system write elsewhere.
fn folder(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.file_attributes() & REPARSE_POINT != 0 || !found.is_dir() => Err(format!("{} is not a plain folder. Remove it first.", path.display())),
        Ok(_) => Ok(()),
        Err(_) => std::fs::create_dir(path).map_err(|e| format!("{} could not be made: {e}", path.display())),
    }
}

/// Whether there is such a file. A link in its place would have the system hand out what it points to.
fn file(path: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.file_attributes() & REPARSE_POINT != 0 || !found.is_file() => Err(format!("{} is not a plain file. Remove it first.", path.display())),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{} cannot be looked at: {e}", path.display())),
    }
}

/// Makes `path` the administrators' and lets only those in `may` at it.
fn permit(path: &Path, may: &[(&str, &str)], everything_in_it: bool) -> Result<(), String> {
    let path = path.to_string_lossy();
    if everything_in_it {
        run("icacls.exe", &[&path, "/setowner", ADMINS, "/t", "/l", "/q"])?;
        run("icacls.exe", &[&path, "/reset", "/t", "/l", "/q"])?;
    } else {
        run("icacls.exe", &[&path, "/setowner", ADMINS, "/l", "/q"])?;
    }
    let grants: Vec<String> = may.iter().map(|(who, what)| format!("{who}:(OI)(CI){what}")).collect();
    let mut args = vec![&*path, "/inheritance:r", "/grant:r"];
    args.extend(grants.iter().map(String::as_str));
    args.push("/q");
    run("icacls.exe", &args).map(drop)
}

fn service(name: &str, display: &str, role: &str, account: &str, needs: &str) -> Result<(), String> {
    let program = format!("\"{}\" {role}", installed().display());
    let verb = if exists(name) { "config" } else { "create" };
    let mut args = vec![verb, name, "binPath=", &program, "start=", "auto", "obj=", account, "DisplayName=", display];
    if !needs.is_empty() {
        args.extend(["depend=", needs]);
    }
    run("sc.exe", &args)?;
    run("sc.exe", &["failure", name, "reset=", "86400", "actions=", "restart/5000/restart/30000/restart/60000"]).map(drop)
}

/// Tries again for a while: a service says it has stopped a moment before its process has let go of the program.
fn freed<T>(mut attempt: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        match attempt() {
            Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(200)),
            done => return done,
        }
    }
}

fn need_admin() -> Result<(), String> {
    if sys::is_admin() { Ok(()) } else { Err("This needs an administrator.".into()) }
}

fn runs(service: &str) -> bool {
    run("sc.exe", &["query", service]).is_ok_and(|said| said.lines().any(|l| l.contains("STATE") && l.split_whitespace().nth(2) == Some("4")))
}

/// Whether both services run and the helper answers, and still do a while later: a program that ends soon after
/// its start would pass one look.
fn up() -> bool {
    let both = || installed().is_file() && runs(SERVICE) && runs(HELPER) && pipe::ask(SERVICE_PIPE, &Job::Updates {}).is_ok();
    let until = Instant::now() + Duration::from_secs(30);
    while !both() {
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    // What a scanner distrusts it takes away soon after it first ran, so a start alone is not enough.
    let until = Instant::now() + Duration::from_secs(60);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_secs(2));
        if !both() {
            return false;
        }
    }
    true
}

/// Run by the helper from `update\now.exe`, a copy of the program in use: the new one, `next.exe` beside it, sets
/// itself up, which stops the helper. Should it not come up, or not stay for a minute, this one is set up again.
/// What is left beside it, `done` or `back`, tells the helper that runs then how it went (helper/update/lumagame.rs).
pub fn put() -> Result<(), String> {
    need_admin()?;
    let now = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = now.parent().ok_or("This program has no folder.")?;
    let tried = Command::new(folder.join("next.exe")).arg("setup").creation_flags(CREATE_NO_WINDOW).status();
    let good = tried.as_ref().is_ok_and(|s| s.success()) && up();
    // Taken away rather than broken: the program is gone from where it was set up, or could not even be run.
    let taken = !good && (tried.is_err() || !installed().is_file());
    let again = if good { Ok(()) } else { setup("localhost", &[]) };
    let (word, why) = if good {
        ("done", "")
    } else if taken {
        ("back", "Windows took the new version away, so the one before is back. Protection history in Windows Security says why.")
    } else {
        ("back", "")
    };
    let word = folder.join(word);
    std::fs::write(&word, why).map_err(|e| format!("{} could not be written: {e}", word.display()))?;
    again
}

pub fn setup(computer: &str, names: &[String]) -> Result<(), String> {
    need_admin()?;
    stop(SERVICE)?;
    stop(HELPER)?;

    let program = installed();
    let running = std::env::current_exe().map_err(|e| e.to_string())?;
    if running != program {
        std::fs::create_dir_all(program.parent().unwrap_or(&program)).map_err(|e| e.to_string())?;
        freed(|| std::fs::copy(&running, &program)).map_err(|e| format!("The program could not be copied: {e}"))?;
    }
    std::fs::write(program.with_file_name("lumagame.ico"), ICON).map_err(|e| format!("The icon could not be written: {e}"))?;

    // The helper first: the other service runs as an account that exists once its service does.
    service(HELPER, "LumaGame PC (helper)", "helper", "LocalSystem", "")?;
    service(SERVICE, "LumaGame PC", "service", ACCOUNT, HELPER)?;
    run("sc.exe", &["sidtype", SERVICE, "unrestricted"])?;
    run("sc.exe", &["privs", SERVICE, "SeChangeNotifyPrivilege"])?;
    let account = format!("*{}", sys::sid_of(ACCOUNT).map_err(|e| format!("The service's account is not there: {e}"))?);

    let games = games_folder();
    folder(&games)?;
    // As pc-setup has it: the games' programs are there, and every account may read but not change them.
    permit(&games, &[(SYSTEM, "F"), (ADMINS, "F"), (USERS, "RX")], false)?;
    let (pc, helper) = (games.join("pc"), games.join("helper"));
    folder(&pc)?;
    folder(&helper)?;
    // The certificate's key is the service's alone. An administrator has to take it to be allowed to set its permissions, and set
    // those before its owner can be changed like that of everything else.
    let key = pc.join("key.pem");
    let kept = file(&key)?;
    if kept {
        run("takeown.exe", &["/f", &key.to_string_lossy(), "/a"])?;
        run("icacls.exe", &[&key.to_string_lossy(), "/reset", "/l", "/q"])?;
    }
    permit(&pc, &[(SYSTEM, "F"), (ADMINS, "F"), (&account, "F")], true)?;
    permit(&helper, &[(SYSTEM, "F"), (ADMINS, "F"), (&account, "RX")], true)?;
    if kept {
        run("icacls.exe", &[&key.to_string_lossy(), "/inheritance:r", "/grant:r", &format!("{account}:F"), "/q"])?;
    }
    let owner = helper.join("owner.txt");
    let sid = sys::current_sid().map_err(|e| e.to_string())?;
    // An update is put in by the system, which leaves the account that set the app up as the owner.
    if format!("*{sid}") != SYSTEM || !owner.exists() {
        std::fs::write(owner, sid).map_err(|e| e.to_string())?;
    }
    let settings = pc.join("settings.json");
    if !names.is_empty() || !settings.exists() {
        add_names(&settings, names)?;
    }

    for (name, port) in RULES {
        let rule = format!("name={name}");
        let _ = run("netsh.exe", &["advfirewall", "firewall", "delete", "rule", &rule]);
        run(
            "netsh.exe",
            &["advfirewall", "firewall", "add", "rule", &rule, "dir=in", "action=allow", "protocol=TCP", &format!("localport={port}"), "profile=private", "remoteip=localsubnet", &format!("program={}", program.display())],
        )?;
    }

    run("sc.exe", &["start", HELPER])?;
    run("sc.exe", &["start", SERVICE])?;
    println!("LumaGame on the PC is set up: https://{computer}:{PORT}");
    let certificate = pc.join("cert.pem");
    let until = Instant::now() + Duration::from_secs(20);
    while !certificate.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
    match rustls::pki_types::pem::PemObject::from_pem_file(&certificate) {
        Ok::<rustls::pki_types::CertificateDer, _>(cert) => println!("Certificate fingerprint (SHA-256): {}", http::fingerprint(&cert)),
        Err(e) => println!("The service has not made its certificate yet ({e}); see its log."),
    }
    println!("The window on this PC: \"{}\" open", program.display());
    Ok(())
}

pub fn remove() -> Result<(), String> {
    need_admin()?;
    for name in [SERVICE, HELPER] {
        stop(name)?;
        if exists(name) {
            run("sc.exe", &["delete", name])?;
        }
    }
    for (name, _) in RULES {
        let _ = run("netsh.exe", &["advfirewall", "firewall", "delete", "rule", &format!("name={name}")]);
    }
    let program = installed();
    let _ = std::fs::remove_file(program.with_file_name("lumagame.ico"));
    let running_it = std::env::current_exe().is_ok_and(|running| running == program);
    if program.exists() && (running_it || freed(|| std::fs::remove_file(&program)).is_err()) {
        println!("Delete {} by hand: it cannot delete itself.", program.display());
    }
    println!("Removed. Its data stays in {}.", games_folder().join("pc").display());
    Ok(())
}

/// Prints the one-time address for the first window.
pub fn code(computer: &str) -> Result<(), String> {
    let answer = pipe::ask(OWNER_PIPE, &Job::Code {})?;
    let code = answer["code"].as_str().ok_or("The helper's answer has no code.")?;
    println!("Open within two minutes, once: https://localhost:{PORT}/first/{code}");
    println!("From another computer at home:  https://{computer}:{PORT}/first/{code}");
    Ok(())
}
