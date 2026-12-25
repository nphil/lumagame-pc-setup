//! Steam's libraries and the manifest of each game in them: what is read, and the three things that are written.
//! The files are the player's to write, so none is trusted to be small or to stay in its library, and whoever
//! writes or removes does so with the player's rights.

use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::{appinfo, vdf};

/// Bits of a manifest's `StateFlags`.
pub const NEEDS_UPDATE: u32 = 2;
pub const INSTALLED: u32 = 4;
pub const PLAYED: u32 = 64;
pub const PAUSED: u32 = 512;
/// Steam has begun an update or an install. It stays so until that is over, also while it is paused.
pub const STARTED: u32 = 1024;

/// Steam's own parts, which have manifests and are no games.
const TOOLS: [u32; 1] = [228_980];
const FILE: u64 = 1 << 20;
const MANIFESTS: usize = 4000;
/// Of Steam's log, this much of its end is read.
const LOG: u64 = 1 << 20;

/// The libraries `libraryfolders.vdf` names, Steam's own folder among them.
pub fn libraries(steam: &Path) -> Vec<PathBuf> {
    let mut all = vec![steam.to_path_buf()];
    let listed = read(&steam.join("steamapps").join("libraryfolders.vdf"));
    let folders = listed.as_ref().and_then(|file| vdf::map(file, "libraryfolders"));
    for (_, folder) in folders.into_iter().flatten() {
        let vdf::Value::Map(folder) = folder else { continue };
        let Some(path) = vdf::text(folder, "path") else { continue };
        // A share would have the system sign in to another machine.
        if path.starts_with(r"\\") || path.starts_with("//") || !Path::new(path).is_absolute() {
            continue;
        }
        let path = PathBuf::from(path);
        let same = |a: &PathBuf| a.to_string_lossy().eq_ignore_ascii_case(&path.to_string_lossy());
        if all.len() < 16 && !all.iter().any(same) && path.join("steamapps").is_dir() {
            all.push(path);
        }
    }
    all
}

fn read(path: &Path) -> Option<vdf::Map> {
    let mut text = Vec::new();
    fs::File::open(path).ok()?.take(FILE).read_to_end(&mut text).ok()?;
    vdf::parse(&String::from_utf8_lossy(&text))
}

#[derive(Debug, Clone, Default)]
pub struct Manifest {
    pub app: u32,
    pub name: String,
    pub folder: String,
    pub flags: u32,
    pub size: u64,
    pub build: u64,
    pub target: u64,
    pub to_fetch: u64,
    pub fetched: u64,
    /// Unix seconds.
    pub updated: u64,
    /// Its owner has it updated only when it is started.
    pub at_launch_only: bool,
}

impl Manifest {
    pub fn installed(&self) -> bool {
        self.flags & INSTALLED != 0
    }

    pub fn needs_update(&self) -> bool {
        self.installed() && (self.flags & NEEDS_UPDATE != 0 || (self.target != 0 && self.target != self.build))
    }

    /// Something is left for Steam to do with it.
    pub fn pending(&self) -> bool {
        self.flags & (NEEDS_UPDATE | STARTED | PAUSED) != 0
    }

    /// Steam is at it, or it is the next one.
    pub fn under_way(&self) -> bool {
        self.flags & STARTED != 0 && self.flags & PAUSED == 0
    }
}

/// What Steam is at with a game, by the log it writes of its work. The manifest is written as that begins and when it is over, and stands still in
/// between: a check of 176 s never showed in it, and a download of 28 GB was at 0 all the while (2026-12-24).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Told {
    pub step: Step,
    pub sizes: Option<Sizes>,
    /// It is over, well or with Steam's own word for why not.
    pub over: Option<Result<(), String>>,
}

/// In bytes, as Steam planned it when it began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sizes {
    pub to_fetch: u64,
    /// What it writes to the drive for that, and what of it was there already.
    pub to_store: u64,
    pub stored: u64,
}

impl Sizes {
    /// `download 0/28553493712, store 0/0, reuse 0/3910595596, delta 0/1338801810, stage 0/33661337574`
    fn of(text: &str) -> Option<Sizes> {
        let part = |name: &str| {
            let (had, all) = text.split(',').find_map(|part| part.trim().strip_prefix(name))?.trim().split_once('/')?;
            Some((had.parse::<u64>().ok()?, all.parse::<u64>().ok()?))
        };
        let ((_, to_fetch), (stored, to_store)) = (part("download ")?, part("stage ")?);
        (to_fetch > 0 && to_store > 0).then_some(Sizes { to_fetch, to_store, stored })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Step {
    #[default]
    Waiting,
    Checking,
    Fetching,
    Storing,
    Paused,
}

fn log(steam: &Path, from: u64) -> Option<(u64, Vec<u8>)> {
    let mut file = fs::File::open(steam.join("logs").join("content_log.txt")).ok()?;
    let length = file.metadata().ok()?.len();
    // One that is shorter than it was has been begun anew.
    let from = if from > length { 0 } else { from }.max(length.saturating_sub(LOG));
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut text = Vec::new();
    file.take(LOG).read_to_end(&mut text).ok()?;
    Some((from, text))
}

/// Where in the log the work on a game begins that is not over yet, or the next one will.
pub fn since(steam: &Path, app: u32) -> u64 {
    let Some((mut at, text)) = log(steam, 0) else { return 0 };
    let over = format!("AppID {app} scheduler finished : removed");
    let mut since = at;
    for line in text.split_inclusive(|&b| b == b'\n') {
        at += line.len() as u64;
        if String::from_utf8_lossy(line).contains(&over) {
            since = at;
        }
    }
    since
}

/// What the log says of a game from there on.
pub fn told(steam: &Path, app: u32, since: u64) -> Told {
    let mut told = Told::default();
    let Some((_, text)) = log(steam, since) else { return told };
    let its = format!("AppID {app} ");
    for line in String::from_utf8_lossy(&text).lines() {
        if line.contains("] Client version: ") {
            told.step = Step::Waiting; // Steam was started anew
        }
        let Some((_, says)) = line.split_once(&its) else { continue };
        if let Some(at) = says.strip_prefix("App update changed : ") {
            told.step = match at {
                _ if at.contains("Verifying") => Step::Checking,
                _ if at.contains("Downloading") => Step::Fetching,
                _ if at.contains("Staging") || at.contains("Committing") => Step::Storing,
                _ => continue,
            };
        } else if let Some(sizes) = says.strip_prefix("update started : ") {
            told.sizes = Sizes::of(sizes);
        } else if let Some(end) = says.strip_prefix("scheduler finished : ") {
            let result = end.split_once("(result ").and_then(|(_, rest)| rest.split_once(',')).map_or("", |(result, _)| result);
            if !end.starts_with("removed") {
                // It comes back to it, for a game's workshop items for one.
                told.step = if result == "Suspended" { Step::Paused } else { Step::Waiting };
            } else if result == "No Error" {
                told.over = Some(Ok(()));
            } else {
                told.over = Some(Err(result.chars().filter(|c| c.is_ascii_alphanumeric() || *c == ' ').take(60).collect()));
            }
        }
    }
    told
}

fn file_of(library: &Path, app: u32) -> PathBuf {
    library.join("steamapps").join(format!("appmanifest_{app}.acf"))
}

pub fn manifest(library: &Path, app: u32) -> Option<Manifest> {
    let file = read(&file_of(library, app))?;
    let state = vdf::map(&file, "AppState")?;
    let number = |key: &str| vdf::text(state, key).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    Some(Manifest {
        app,
        name: vdf::text(state, "name").unwrap_or_default().chars().take(200).collect(),
        folder: vdf::text(state, "installdir").unwrap_or_default().into(),
        flags: number("StateFlags") as u32,
        size: number("SizeOnDisk"),
        build: number("buildid"),
        target: number("TargetBuildID"),
        to_fetch: number("BytesToDownload"),
        fetched: number("BytesDownloaded"),
        updated: number("LastUpdated"),
        at_launch_only: number("AutoUpdateBehavior") == 1,
    })
}

fn apps(library: &Path) -> impl Iterator<Item = u32> {
    let entries = fs::read_dir(library.join("steamapps")).into_iter().flatten().filter_map(Result::ok);
    entries.filter_map(|e| e.file_name().to_str()?.strip_prefix("appmanifest_")?.strip_suffix(".acf")?.parse().ok()).take(MANIFESTS)
}

/// Every game any library has something of, with the library.
pub fn manifests(libraries: &[PathBuf]) -> Vec<(&Path, Manifest)> {
    let mut all = Vec::new();
    for library in libraries {
        for app in apps(library).filter(|app| !TOOLS.contains(app)) {
            if let Some(found) = manifest(library, app) {
                all.push((library.as_path(), found));
            }
        }
    }
    all
}

/// The name a folder for a game may have: one folder down from `common`, and one Windows takes as it is written.
fn folder_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= 200 && !name.contains(['/', '\\', ':']) && !name.ends_with(['.', ' ']) && !name.chars().any(char::is_control)
}

fn write(path: &Path, file: &vdf::Map) -> io::Result<()> {
    let half = path.with_extension("acf.lumagame");
    fs::write(&half, vdf::write(file))?;
    fs::rename(&half, path)
}

/// The manifest of a game that is to be fetched: Steam, when it starts, sees an update it began and carries it
/// out. Only while Steam is closed.
pub fn ask_for(steam: &Path, library: &Path, app: u32) -> io::Result<()> {
    let path = file_of(library, app);
    if path.exists() {
        return flag(library, app, NEEDS_UPDATE | STARTED);
    }
    let (name, folder) = appinfo::lookup(steam, app).unwrap_or_default();
    let folder = folder.filter(|f| folder_ok(f)).unwrap_or_else(|| format!("app_{app}"));
    let text = |v: String| vdf::Value::Text(v);
    let state = vec![
        ("appid".into(), text(app.to_string())),
        ("Universe".into(), text("1".into())),
        ("name".into(), text(name.unwrap_or_default())),
        ("StateFlags".into(), text((NEEDS_UPDATE | STARTED).to_string())),
        ("installdir".into(), text(folder)),
    ];
    fs::create_dir_all(library.join("steamapps"))?;
    write(&path, &vec![("AppState".into(), vdf::Value::Map(state))])
}

/// Sets a manifest's flags and takes any hour set for its update away. Only while Steam is closed.
pub fn flag(library: &Path, app: u32, flags: u32) -> io::Result<()> {
    let path = file_of(library, app);
    let cannot = || io::Error::new(io::ErrorKind::InvalidData, "the game's manifest cannot be read");
    let mut file = read(&path).ok_or_else(cannot)?;
    let Some((_, vdf::Value::Map(state))) = file.iter_mut().find(|(key, _)| key.eq_ignore_ascii_case("AppState")) else { return Err(cannot()) };
    vdf::set(state, "StateFlags", flags.to_string());
    vdf::set(state, "ScheduledAutoUpdate", "0");
    write(&path, &file)
}

/// Takes a game off its drive: its folder under `steamapps\common`, what was half fetched, and its manifest.
/// Saves lie elsewhere and stay. Only while Steam is closed.
pub fn remove(library: &Path, app: u32) -> io::Result<()> {
    let refuse = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
    let found = manifest(library, app).ok_or_else(|| refuse("the game's manifest cannot be read"))?;
    let apps_folder = library.join("steamapps");
    let common = apps_folder.join("common");
    if folder_ok(&found.folder) {
        let shared = apps(library).any(|other| other != app && manifest(library, other).is_some_and(|m| m.folder.eq_ignore_ascii_case(&found.folder)));
        if !shared {
            gone(&common.join(&found.folder))?;
        }
    } else if !found.folder.is_empty() {
        return Err(refuse("its folder is not one of this library"));
    }
    gone(&apps_folder.join("downloading").join(app.to_string()))?;
    fs::remove_file(file_of(library, app))
}

/// Removes a folder and what is in it. A link is taken away as a link: where it leads is left alone.
fn gone(folder: &Path) -> io::Result<()> {
    match fs::symlink_metadata(folder) {
        Ok(found) if found.is_symlink() => Err(io::Error::new(io::ErrorKind::InvalidData, "its folder is a link to another place")),
        // `remove_dir_all` does not follow links inside.
        Ok(found) if found.is_dir() => fs::remove_dir_all(folder),
        Ok(_) => fs::remove_file(folder),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(dir: &Path, app: u32, folder: &str) {
        let apps = dir.join("steamapps");
        fs::create_dir_all(apps.join("common")).unwrap();
        let folder = folder.replace('\\', "\\\\");
        fs::write(file_of(dir, app), format!("\"AppState\"\n{{\n\"appid\" \"{app}\"\n\"StateFlags\" \"4\"\n\"installdir\" \"{folder}\"\n}}\n")).unwrap();
    }

    #[test]
    fn the_log_says_what_steam_is_at() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join("content_log.txt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        assert_eq!((since(dir.path(), 5), told(dir.path(), 5, 0)), (0, Told::default()), "there is none yet");
        let mut text = String::new();
        let mut say = |lines: &[&str]| {
            text += &lines.iter().map(|line| format!("[2026-12-24 19:29:42] {line}\r\n")).collect::<String>();
            fs::write(&path, &text).unwrap();
            text.len() as u64
        };
        let before = say(&["AppID 5 App update changed : Running Update,Downloading,Staging,", "AppID 5 scheduler finished : removed from schedule (result No Error, state 0xc) "]);
        assert_eq!(told(dir.path(), 5, 0).over, Some(Ok(())));
        assert_eq!(since(dir.path(), 5), before);
        say(&[
            "AppID 5 App update changed : Running Update,",
            "AppID 5 update started : download 0/28553493712, store 0/0, reuse 0/3910595596, delta 0/1338801810, stage 0/33661337574 ",
            "AppID 5 App update changed : Running Update,Downloading,Staging,",
            "Current download rate: 902.808 Mbps",
            "AppID 55 App update changed : Running Update,Committing,",
        ]);
        let sizes = Some(Sizes { to_fetch: 28_553_493_712, to_store: 33_661_337_574, stored: 0 });
        assert_eq!(told(dir.path(), 5, before), Told { step: Step::Fetching, sizes, over: None });
        say(&["AppID 5 App update changed : Running Update,Staging,"]);
        assert_eq!(told(dir.path(), 5, before).step, Step::Storing);
        say(&["AppID 5 scheduler finished : staying in schedule (result Suspended, state 0x40a) "]);
        assert_eq!(told(dir.path(), 5, before).step, Step::Paused);
        say(&["AppID 5 scheduler finished : staying in schedule (result No Error, state 0xc) "]);
        assert_eq!(told(dir.path(), 5, before), Told { step: Step::Waiting, sizes, over: None }, "its workshop items are next");
        say(&["AppID 5 App update changed : Running Update,Verifying Installed,", "Client version: 1797911173"]);
        assert_eq!(told(dir.path(), 5, before).step, Step::Waiting, "Steam was started anew");
        assert_eq!(told(dir.path(), 5, 1 << 40).over, Some(Ok(())), "a log that was begun anew is read from its start");
    }

    #[test]
    fn a_folder_that_leads_out_of_the_library_is_not_removed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let outside = dir.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("kept"), "x").unwrap();
        for (app, folder) in [(1, ".."), (2, r"..\..\outside"), (3, "../../outside"), (4, "C:"), (5, "x ."), (6, ".")] {
            library(&root, app, folder);
            assert!(remove(&root, app).is_err(), "{folder}");
            assert!(file_of(&root, app).exists(), "{folder}");
        }
        #[cfg(unix)]
        {
            let common = root.join("steamapps").join("common");
            std::os::unix::fs::symlink(&outside, common.join("linked")).unwrap();
            library(&root, 7, "linked");
            assert!(remove(&root, 7).is_err());
            // A link inside a game's folder goes, and what it leads to stays.
            fs::create_dir_all(common.join("game")).unwrap();
            std::os::unix::fs::symlink(&outside, common.join("game").join("out")).unwrap();
            library(&root, 8, "game");
            remove(&root, 8).unwrap();
            assert!(!common.join("game").exists());
        }
        assert!(outside.join("kept").exists() && root.join("steamapps").join("common").exists());
    }

    #[test]
    fn a_folder_two_games_name_stays_for_the_other() {
        let dir = tempfile::tempdir().unwrap();
        library(dir.path(), 1, "Both");
        library(dir.path(), 2, "both");
        let game = dir.path().join("steamapps").join("common").join("Both");
        fs::create_dir_all(&game).unwrap();
        remove(dir.path(), 1).unwrap();
        assert!(game.exists() && !file_of(dir.path(), 1).exists() && file_of(dir.path(), 2).exists());
    }

    #[test]
    fn only_libraries_on_this_machine_that_are_there_are_taken() {
        let dir = tempfile::tempdir().unwrap();
        let steam = dir.path().join("Steam");
        let other = dir.path().join("Games");
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        fs::create_dir_all(other.join("steamapps")).unwrap();
        let entry = |n: u32, path: &str| format!("\"{n}\" {{ \"path\" \"{}\" }}\n", path.replace('\\', "\\\\"));
        let listed = [entry(0, &steam.to_string_lossy()), entry(1, &other.to_string_lossy()), entry(2, r"\\server\share"), entry(3, "relative"), entry(4, "/not/there")];
        fs::write(steam.join("steamapps").join("libraryfolders.vdf"), format!("\"libraryfolders\" {{ {} }}", listed.concat())).unwrap();
        assert_eq!(libraries(&steam), [steam, other]);
    }
}
