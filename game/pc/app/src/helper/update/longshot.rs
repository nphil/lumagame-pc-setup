//! Longshot, the recompiled Ocarina of Time. A new release is a new folder in the launcher's `versions`, built
//! there by the release's own program as the player, with the profile and cache a start of the game uses. It is
//! made under the name `.<tag>`, which the library's look passes over (game/pc/games/known.ts), and takes its
//! name once it is built. Everything in the player's folders is done with the player's rights.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};

use super::{Done, Offer, Run, Updatable, size_of_all, stated, tag};
use crate::helper::punktfunk::{self, LongshotStart};
use crate::helper::{Player, System};
use crate::store::log;

pub const LIST: &str = "https://git.magicbean.dev/api/v1/repos/MagicBeanDev/Longshot/releases/latest";
const FILES: &str = "https://git.magicbean.dev/MagicBeanDev/Longshot/releases/download";
/// What the game's first build makes beside the version itself: its graphics programs.
const PREPARED: u64 = 3 << 30;
const BUILD: &str = r"builds/default";
const RECORD: &str = "longshot_build.json";
const PROGRAM: &str = "Longshot.exe";
/// The optional upscalers of a build, each with the maker whose licence comes with it.
const UPSCALERS: [(&str, &str); 3] = [("dlss", "nvidia"), ("fsr4", "amd"), ("xess", "intel")];

pub struct Longshot;

struct Setup {
    start: LongshotStart,
    versions: PathBuf,
    /// The version in use.
    current: PathBuf,
}

fn setup(system: &dyn System) -> Result<Setup, String> {
    let start = punktfunk::library(system)
        .ok()
        .as_deref()
        .and_then(punktfunk::longshot_start)
        .ok_or("No game on this PC is started by Longshot.")?;
    let by_hand = "Longshot's launcher did not set this Zelda up, so it cannot be updated from here.";
    let versions = punktfunk::versions_of(&start.program).filter(|_| start.profile.is_some()).ok_or(by_hand)?.to_path_buf();
    let current = punktfunk::newest_built(&versions).or_else(|| start.program.parent().map(Path::to_path_buf)).ok_or(by_hand)?;
    Ok(Setup { start, versions, current })
}

fn upscalers(version: &Path) -> Vec<String> {
    let record: Option<Value> = fs::read(version.join(BUILD).join(RECORD)).ok().and_then(|b| serde_json::from_slice(&b).ok());
    record.and_then(|r| r["upscalers"].as_array().map(|a| a.iter().filter_map(|u| u.as_str().map(str::to_string)).collect())).unwrap_or_default()
}

/// Makes a console program one without a window of its own, as Longshot's launcher does with what it installs.
fn windowless(program: &Path) -> Result<(), String> {
    let odd = || "The download is not a program for Windows.".to_string();
    let patch = || -> io::Result<bool> {
        let mut file = OpenOptions::new().read(true).write(true).open(program)?;
        let mut at = |position: u64, into: &mut [u8]| file.seek(SeekFrom::Start(position)).and_then(|_| file.read_exact(into));
        let (mut name, mut header, mut magic) = ([0; 2], [0; 4], [0; 4]);
        at(0, &mut name)?;
        at(0x3c, &mut header)?;
        let header = u64::from(u32::from_le_bytes(header));
        at(header, &mut magic)?;
        if &name != b"MZ" || &magic != b"PE\0\0" {
            return Ok(false);
        }
        // The subsystem: 2 has windows of its own, 3 the console.
        file.seek(SeekFrom::Start(header + 24 + 68))?;
        file.write_all(&2u16.to_le_bytes())?;
        Ok(true)
    };
    match patch() {
        Ok(true) => Ok(()),
        _ => Err(odd()),
    }
}

/// Fills the new version's folder: the program, the launcher's note of which release it is, and what the
/// launcher noted beside the version in use.
fn lay_out(source: &mut File, offer: &Offer, current: &Path, into: &Path, name: &str) -> io::Result<()> {
    fs::create_dir(into)?;
    io::copy(source, &mut File::create(into.join(PROGRAM))?)?;
    let release = &offer.record;
    let note = json!({
        "v": 1, "version": release["version"], "channel": release["channel"], "platform": release["platform"],
        "full": release["full"], "program": PROGRAM, "stamps": release["stamps"],
    });
    fs::write(into.join("longshot_release.json"), format!("{note:#}\n"))?;
    if let Ok(mut version) = fs::read(current.join("version.json")).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(io::Error::other))
        && let Some(fields) = version.as_object_mut()
    {
        let with_v = fields.get("version").and_then(Value::as_str).is_some_and(|v| v.starts_with('v'));
        fields.insert("id".into(), name.into());
        fields.insert("version".into(), if with_v { name } else { name.trim_start_matches(['v', 'V']) }.into());
        fs::write(into.join("version.json"), format!("{version:#}\n"))?;
    }
    let instance = current.join("launcher-instance.json");
    if instance.is_file() {
        fs::copy(instance, into.join("launcher-instance.json"))?;
    }
    Ok(())
}

/// The build as the release's own program does it without a window (`recomplauncher.json` in Longshot's
/// repository), saying how far it is on its lines. It gets the upscalers the build in use has (`had`), and with
/// them the licences accepted for that one.
fn build(run: &Run, player: &dyn Player, start: &LongshotStart, had: &[String], folder: &Path) -> Result<(), String> {
    let profile = start.profile.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut args = ["build", "--profile", &profile, "--output", "recomplauncher", "--compile-shaders", "most"].map(String::from).to_vec();
    let (upscalers, makers): (Vec<_>, Vec<_>) = UPSCALERS.into_iter().filter(|(upscaler, _)| had.iter().any(|h| h == upscaler)).unzip();
    if !upscalers.is_empty() {
        args.extend(["--upscaler".into(), upscalers.join(","), "--accept-licenses".into(), makers.join(",")]);
    }
    let mut said = None;
    let mut last = Vec::new();
    run.step("Building", Some(0));
    let code = player.run(&folder.join(PROGRAM), &args, &start.env, &mut |line| {
        if let Some(rest) = line.strip_prefix("progress ") {
            if let Some(done) = rest.split(' ').next().and_then(|n| n.parse::<f64>().ok()) {
                run.step("Building", Some((done * 100.0).clamp(0.0, 100.0) as u8));
            }
            return;
        }
        if let Some(error) = line.strip_prefix("error ") {
            said = Some(error.chars().take(200).collect::<String>());
        }
        if last.len() == 20 {
            last.remove(0);
        }
        last.push(line.chars().take(300).collect::<String>());
    });
    let built = folder.join(BUILD);
    if matches!(code, Ok(0)) && built.join(RECORD).is_file() && built.join("longshot-game.exe").is_file() {
        return Ok(());
    }
    for line in &last {
        log(&format!("longshot: {line}"));
    }
    Err(match (code, said) {
        (Err(e), _) => format!("The build did not finish: {e}."),
        (_, Some(said)) => format!("Longshot could not build it: {}.", said.trim_end_matches('.')),
        _ => "Longshot could not build it.".into(),
    })
}

fn copy_all(from: &Path, into: &Path) -> io::Result<()> {
    fs::create_dir(into)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (from, into) = (entry.path(), into.join(entry.file_name()));
        if from.is_dir() { copy_all(&from, &into)? } else { fs::copy(from, into).map(drop)? }
    }
    Ok(())
}

/// Copies the player's saves before another version plays them, which Longshot's guide asks for: an older one may
/// not read what a newer one wrote. The copy lies as the launcher's own do, a folder in `save-backups` with what
/// the save folder holds.
fn back_up_saves(player: &dyn Player, setup: &Setup, name: &str) -> Result<(), String> {
    let Some(saves) = setup.start.profile.as_ref().map(|profile| profile.join("saves").join("save")) else { return Ok(()) };
    let backups = setup.versions.with_file_name("save-backups");
    player
        .act(&mut || {
            if !saves.try_exists()? {
                return Ok(());
            }
            fs::create_dir_all(&backups)?;
            let (mut copy, mut n) = (backups.join(name), 1);
            while copy.try_exists()? {
                n += 1;
                copy = backups.join(format!("{name}-{n}"));
            }
            copy_all(&saves, &copy).inspect_err(|_| drop(fs::remove_dir_all(&copy)))
        })
        .map_err(|e| format!("Your saves could not be backed up, so nothing was changed: {e}."))
}

/// Gives the built folder `made` the version's `name`, which puts it in use in place of the current one.
fn take(run: &Run, player: &dyn Player, setup: &Setup, made: &Path, name: &str) -> Result<Done, String> {
    let Setup { versions, current, .. } = setup;
    run.step("Putting it in", None);
    run.unplayed()?;
    back_up_saves(player, setup, &format!("before-{name}"))?;
    player.act(&mut || fs::rename(made, versions.join(name))).map_err(|e| format!("The new version's folder could not be made: {e}."))?;
    // The one kept until now is the one before the one before.
    if let Some(older) = run.kept("longshot").filter(|older| older != current && older.parent() == Some(versions))
        && let Err(e) = player.act(&mut || fs::remove_dir_all(&older))
    {
        log(&format!("{} stays: {e}", older.display()));
    }
    Ok(Done::Finished(Some(current.clone())))
}

impl Updatable for Longshot {
    fn offer(&self, system: &dyn System) -> Result<Offer, String> {
        let list = super::json(system, LIST)?;
        let (tag, version) = tag(&list["tag_name"])?;
        let name = format!("longshot-builder-{tag}-windows-x64");
        let manifest = super::json(system, &format!("{FILES}/{tag}/{name}.json"))?;
        let program = format!("{name}.exe");
        if manifest["version"] != tag || manifest["full"]["name"] != program.as_str() {
            return Err("The maker's list does not fit its release.".into());
        }
        let (size, sha256) = stated(&manifest["full"]["size"], manifest["full"]["sha256"].as_str())?;
        Ok(Offer { version: version.to_string(), url: format!("{FILES}/{tag}/{program}"), size, sha256, record: manifest })
    }

    fn installed(&self, run: &Run) -> Result<String, String> {
        let setup = setup(&*run.system)?;
        run.system.player()?;
        let version = run.system.file_version(&setup.current.join(PROGRAM)).ok_or("The version of Longshot in use cannot be read.")?;
        Ok(version.trim_start_matches('v').to_string())
    }
    fn again(&self, run: &Run, offer: &Offer) -> Option<Result<Done, String>> {
        let setup = setup(&*run.system).ok()?;
        let name = offer.record["version"].as_str()?;
        let aside = setup.versions.join(format!(".{name}"));
        let (program, built) = (aside.join(PROGRAM), aside.join(BUILD));
        let game = built.join("longshot-game.exe");
        let has = upscalers(&aside);
        let whole = built.join(RECORD).is_file()
            && game.is_file()
            && run.system.file_version(&program).is_some_and(|v| v.trim_start_matches('v') == offer.version)
            && upscalers(&setup.current).iter().all(|u| has.contains(u));
        whole.then(|| {
            let player = run.system.player()?;
            // The library starts the newest build, which the one in use would be had it been built again since.
            player
                .act(&mut || OpenOptions::new().write(true).open(&game)?.set_modified(SystemTime::now()))
                .map_err(|e| format!("The new version's folder could not be taken back: {e}."))?;
            take(run, &*player, &setup, &aside, name)
        })
    }

    fn put(&self, run: &Run, offer: &Offer, download: &Path) -> Result<Done, String> {
        let setup = setup(&*run.system)?;
        let Setup { start, versions, current } = &setup;
        let player = run.system.player()?;
        let name = offer.record["version"].as_str().ok_or("The maker's list names no version.")?;
        let half = versions.join(format!(".{name}"));
        if versions.join(name).exists() {
            return Err(format!("There is a folder for {name} already."));
        }
        let room = size_of_all(current).saturating_add(offer.size).saturating_add(PREPARED);
        if run.system.free_space(versions).is_some_and(|free| free < room) {
            return Err("There is not enough free space for the new build.".into());
        }
        windowless(download)?;
        // Opened with the system's rights: the player may not read the helper's folder.
        let mut source = File::open(download).map_err(|e| format!("The download cannot be read: {e}."))?;
        let cannot = |e: io::Error| format!("The new version's folder could not be made: {e}.");
        run.half(&half);
        let made = (|| {
            player
                .act(&mut || {
                    // What an earlier try or Undo set aside goes.
                    for entry in fs::read_dir(versions)?.filter_map(Result::ok) {
                        if entry.file_name().to_string_lossy().starts_with('.') && entry.path().is_dir() {
                            fs::remove_dir_all(entry.path())?;
                        }
                    }
                    lay_out(&mut source, offer, current, &half, name)
                })
                .map_err(cannot)?;
            let had = upscalers(current);
            build(run, &*player, start, &had, &half)?;
            let has = upscalers(&half);
            let lost: Vec<String> = had.iter().filter(|u| !has.contains(u)).map(|u| u.to_uppercase()).collect();
            if !lost.is_empty() {
                return Err(format!("The new build came out without {}, so the old one stays.", lost.join(" and ")));
            }
            take(run, &*player, &setup, &half, name)
        })();
        if made.is_err()
            && let Err(e) = player.act(&mut || if half.exists() { fs::remove_dir_all(&half) } else { Ok(()) })
        {
            log(&format!("{} stays for now: {e}", half.display()));
        }
        made
    }

    fn back(&self, run: &Run, kept: &Path) -> Result<Done, String> {
        let gone = "The version before is not there any more.";
        let versions = kept.parent().filter(|_| kept.join(PROGRAM).is_file()).ok_or(gone)?;
        let newest = punktfunk::newest_built(versions).filter(|newest| newest != kept).ok_or("The version before is in use already.")?;
        let name = newest.file_name().ok_or(gone)?.to_string_lossy();
        let aside = versions.join(format!(".{name}"));
        let setup = setup(&*run.system)?;
        let player = run.system.player()?;
        run.unplayed()?;
        back_up_saves(&*player, &setup, &format!("before-undo-of-{name}"))?;
        player
            .act(&mut || {
                if aside.exists() {
                    fs::remove_dir_all(&aside)?;
                }
                fs::rename(&newest, &aside)
            })
            .map_err(|e| format!("The new version could not be set aside: {e}."))?;
        Ok(Done::Finished(None))
    }
}
