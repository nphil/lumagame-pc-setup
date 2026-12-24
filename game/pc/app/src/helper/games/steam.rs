//! Steam's libraries and the manifest of each game in them: what is read, and the three things that are written.
//! The files are the player's to write, so none is trusted to be small or to stay in its library, and whoever
//! writes or removes does so with the player's rights.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::{appinfo, vdf};

/// Bits of a manifest's `StateFlags`.
pub const NEEDS_UPDATE: u32 = 2;
pub const INSTALLED: u32 = 4;
pub const PLAYED: u32 = 64;
pub const UPDATING: u32 = 256;
pub const PAUSED: u32 = 512;
pub const STARTED: u32 = 1024;
pub const VALIDATING: u32 = 131_072;
pub const DOWNLOADING: u32 = 1_048_576;
pub const PREALLOCATING: u32 = 524_288;
pub const STAGING: u32 = 2_097_152;
pub const COMMITTING: u32 = 4_194_304;
/// Steam is working on the game's files at this moment.
pub const WORKING: u32 = UPDATING | VALIDATING | PREALLOCATING | DOWNLOADING | STAGING | COMMITTING;

/// Steam's own parts, which have manifests and are no games.
const TOOLS: [u32; 1] = [228_980];
const FILE: u64 = 1 << 20;
const MANIFESTS: usize = 4000;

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
    pub staged: u64,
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
        self.flags & (NEEDS_UPDATE | STARTED | PAUSED | WORKING) != 0
    }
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
        staged: number("BytesStaged"),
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
