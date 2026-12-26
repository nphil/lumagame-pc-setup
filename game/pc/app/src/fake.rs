//! A made-up PC whose data are the samples in `web/fixtures`, for `lumapc run` away from Windows and for the
//! tests. The helper's jobs are the real ones, on a made-up `ProgramData` in a folder.

use std::any::Any;
use std::fs;
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::app::{App, Machine};
use crate::helper::{Client, Jobs, Player, System};
use crate::parts::{Known, Remembered};
use crate::shelf::Drive;
use crate::store::{self, Journal, Undo};
use crate::types::*;
use crate::versions::Fetch;

fn fixture<T: serde::de::DeserializeOwned>(text: &str) -> T {
    serde_json::from_str(text).expect("the fixtures are tested to read")
}

fn now_fixture() -> Now {
    fixture(include_str!("../web/fixtures/now.json"))
}

fn games_fixture() -> Vec<Game> {
    fixture(include_str!("../web/fixtures/games.json"))
}

fn parts_fixture() -> Vec<Part> {
    fixture(include_str!("../web/fixtures/parts.json"))
}

pub struct FakeMachine;

impl Machine for FakeMachine {
    fn name(&self) -> String {
        "gaming-pc".into()
    }
    fn addresses(&self) -> Vec<IpAddr> {
        vec![IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5))]
    }
    fn card(&self) -> Option<Card> {
        now_fixture().card
    }
    fn driver(&self) -> Option<String> {
        Some("621.47".into())
    }
    fn firmware(&self) -> Option<String> {
        Some("94.02.71.80.62".into())
    }
    fn processor(&self) -> Processor {
        now_fixture().processor
    }
    fn memory(&self) -> Memory {
        now_fixture().memory
    }
}

pub struct FakeSystem {
    root: PathBuf,
    shaders: Mutex<bool>,
}

/// A colon cannot be in a folder's name on Windows.
fn folder_name(title: &str) -> String {
    title.replace(':', "")
}

/// `YYYY-MM-DDTHH:MM:SSZ`, as Punktfunk's log stamps its lines.
fn utc(ms: Millis) -> String {
    let secs = (ms / 1000) as i64;
    let (days, secs) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days since 1970 to a date, counting years from March.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}Z", doy - (153 * mp + 2) / 5 + 1, secs / 3600, secs / 60 % 60, secs % 60)
}

impl FakeSystem {
    fn program(&self, game: &Game) -> Vec<String> {
        if game.part.as_deref() == Some("longshot") {
            vec![self.root.join("longshot/versions/4.3.0/Longshot.exe").to_string_lossy().into()]
        } else {
            let folder = self.root.join(folder_name(&game.title));
            vec!["steam".into(), game.id.trim_start_matches("steam:").into(), "single".into(), folder.to_string_lossy().into()]
        }
    }

    fn library(&self) -> Value {
        let mut titles = Vec::new();
        for game in games_fixture() {
            let art = |kind: &str, there: &Option<String>| there.as_ref().map(|_| format!("/api/v1/library/art/{}/{kind}", game.id));
            let args: Vec<Value> = self.program(&game).into_iter().map(|value| json!({ "name": "args", "value": value })).collect();
            titles.push(json!({
                "id": game.id, "store": game.store, "title": game.title,
                "art": { "portrait": art("portrait", &game.art.portrait), "hero": art("hero", &game.art.hero), "logo": art("logo", &game.art.logo) },
                "launch": { "kind": "exec", "value": "play", "args": args },
                "stats": { "last_played_unix_ms": game.last_played.unwrap_or(0) },
            }));
            for way in game.ways.iter().filter(|w| !w.id.is_empty()) {
                let mut args = self.program(&game);
                if game.part.is_none() {
                    args.insert(0, format!("LUMAGAME_SMOOTH={}", self.root.join("LosslessScaling.exe").display()));
                }
                let args: Vec<Value> = args.into_iter().map(|value| json!({ "name": "args", "value": value })).collect();
                titles.push(json!({
                    "id": format!("{}-{}", game.id, way.id), "store": game.store, "title": game.title,
                    "launch": { "kind": "exec", "value": "play", "args": args },
                }));
            }
        }
        Value::Array(titles)
    }

    fn status(&self) -> Value {
        let now = now_fixture();
        let (playing, stream) = (now.playing.expect("the sample plays"), now.stream.expect("the sample streams"));
        json!({
            "video_streaming": true,
            "stream": { "width": stream.width, "height": stream.height, "fps": stream.fps, "bitrate_kbps": (stream.mbps * 1000.0) as u32, "codec": stream.codec },
            "sessions": [{ "id": 1, "hdr": stream.hdr, "client_name": playing.on, "uptime_s": (now.at - playing.since) / 1000 }],
            "games": [{ "session_id": 1, "app_id": format!("{}-{}", playing.game, playing.way), "title": playing.title, "state": "window" }],
        })
    }
}

impl System for FakeSystem {
    fn punktfunk(&self, path: &str, _: usize) -> Result<Vec<u8>, String> {
        Ok(match path {
            "/api/v1/health" => json!({ "status": "ok", "version": "0.49.0" }).to_string().into_bytes(),
            "/api/v1/status" => self.status().to_string().into_bytes(),
            "/api/v1/library" => self.library().to_string().into_bytes(),
            "/api/v1/native/clients" => b"[]".to_vec(),
            // One grey pixel.
            _ => vec![
                0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 0x3a, 0x7e, 0x9b, 0x55, 0, 0, 0, 10, b'I',
                b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0x68, 0, 0, 0, 0x82, 0, 0x81, 0x77, 0xcd, 0x72, 0xb6, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
            ],
        })
    }
    fn punktfunk_log(&self) -> Option<String> {
        Some(format!("{}  INFO pf: drive: win_ms=10000 published=1186 enc_us mean=6600 max=9000\n", utc(store::now_ms())))
    }
    fn sizes(&self) -> Option<String> {
        let sizes: serde_json::Map<String, Value> =
            games_fixture().into_iter().filter_map(|g| Some((g.id, json!({ "wanted": g.size.wanted?, "drawn": g.size.drawn, "state": g.size.state, "at": 0 })))).collect();
        Some(Value::Object(sizes).to_string())
    }
    fn games_folder(&self) -> PathBuf {
        self.root.join("LumaGame")
    }
    fn private_folder(&self) -> PathBuf {
        self.root.join("helper")
    }
    fn shader_store(&self, set: Option<bool>) -> Result<bool, String> {
        let mut on = self.shaders.lock().unwrap_or_else(|e| e.into_inner());
        *on = set.unwrap_or(*on);
        Ok(*on)
    }
    fn file_version(&self, path: &Path) -> Option<String> {
        Some(if path.ends_with("Longshot.exe") { "4.3.0" } else if path.ends_with("LosslessScaling.exe") { "3.3.0" } else { "1.8.1" }.into())
    }
    // Nothing is downloaded or installed on a PC that is made up.
    fn open(&self, _: &str) -> Result<Box<dyn Read + Send>, String> {
        Err("The made-up PC has no internet.".into())
    }
    fn free_space(&self, _: &Path) -> Option<u64> {
        None
    }
    fn steam(&self) -> Option<PathBuf> {
        None
    }
    fn steam_client(&self) -> Client {
        Client::Closed
    }
    fn steam_moved(&self) -> (u64, u64) {
        (0, 0)
    }
    fn volume(&self, _: &Path) -> Option<Drive> {
        None
    }
    fn keep_awake(&self) -> Box<dyn Any> {
        Box::new(())
    }
    fn playing(&self) -> bool {
        false
    }
    fn unzip(&self, _: &Path, _: &str, _: &Path) -> Result<(), String> {
        Err("The made-up PC unpacks nothing.".into())
    }
    fn player(&self) -> Result<Box<dyn Player>, String> {
        Err("The made-up PC has no account for games.".into())
    }
    fn program(&self) -> io::Result<PathBuf> {
        std::env::current_exe()
    }
    fn replace(&self, _: &Path) -> Result<(), String> {
        Err("The made-up PC keeps its program.".into())
    }
}

/// The release lists, without the internet.
pub struct FakeFetch;

impl Fetch for FakeFetch {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let answer = if url.contains("nvidia") || url.contains("geforce") {
            json!({ "IDS": [{ "downloadInfo": { "Version": "621.47" } }] })
        } else if url.contains("MFG-Unlocker") {
            json!({ "tag_name": "v1.8.1" })
        } else if url.contains("Longshot") {
            json!({ "tag_name": "v4.3.1" })
        } else if url.ends_with("lumapc.json") {
            json!({ "version": "0.1.0" })
        } else {
            json!({ "tag_name": "v0.49.0" })
        };
        Ok(answer.to_string().into_bytes())
    }
}

/// What the samples say was there before: devices, changes, ideas and what was last heard of each part.
fn seed(state: &Path) -> std::io::Result<()> {
    if state.join("devices.json").exists() {
        return Ok(());
    }
    let devices: Devices = fixture(include_str!("../web/fixtures/devices.json"));
    let stored: Vec<Value> = devices
        .inside
        .iter()
        .map(|d| json!({ "id": d.id, "name": d.name, "kind": d.kind, "may": d.may, "since": d.since, "used": d.used, "hash": crate::auth::hash(&crate::auth::token()) }))
        .collect();
    store::save(&state.join("devices.json"), &json!({ "next": stored.len(), "devices": stored, "used_first": null }))?;
    store::save(&state.join("settings.json"), &json!({ "pc_name": now_fixture().pc.name }))?;
    store::save(&state.join("ideas.json"), &fixture::<Vec<Idea>>(include_str!("../web/fixtures/ideas.json")))?;
    let mut journal = Journal::open(state.join("changes.jsonl"));
    for change in fixture::<Vec<Change>>(include_str!("../web/fixtures/changes.json")).into_iter().rev() {
        let back = match change.what.as_str() {
            "Graphics kept ready" => Some(Undo::ShaderStore { on: false }),
            "Frame generation for Zelda" => Some(Undo::Frames { on: false }),
            _ => None,
        };
        journal.add(change, back)?;
    }
    let known: Remembered = parts_fixture()
        .into_iter()
        .map(|p| (p.id, Known { newest: p.newest, checked: p.checked, installed: p.installed, since: p.since }))
        .collect();
    store::save(&state.join("checked.json"), &known)
}

/// The app on the made-up PC, with its files under `root`.
pub fn app(root: &Path) -> std::io::Result<Arc<App>> {
    let system = FakeSystem { root: root.join("pc-data"), shaders: Mutex::new(true) };
    for dir in ["LumaGame/frames", "longshot/versions/4.3.0", "Kena Bridge of Spirits/Engine/Binaries", "Satisfactory/Engine/Binaries"] {
        fs::create_dir_all(system.root.join(dir))?;
    }
    fs::write(system.root.join("LumaGame/frames/MFGUnlocker.dll"), "made up")?;
    fs::write(system.root.join("LumaGame/dark.cs"), "made up")?;
    let state = root.join("pc");
    seed(&state)?;
    let helper_folder = system.private_folder();
    Ok(App::new(state, helper_folder, Box::new(FakeMachine), Box::new(Jobs::new(system)), Box::new(FakeFetch)))
}

#[cfg(test)]
pub struct Bed {
    pub dir: tempfile::TempDir,
    pub app: Arc<App>,
}

#[cfg(test)]
impl Bed {
    pub fn new() -> Bed {
        let dir = tempfile::tempdir().unwrap();
        let app = app(dir.path()).unwrap();
        Bed { dir, app }
    }

    /// The made-up PC, empty, with a helper of the test's own.
    pub fn with_helper(helper: Box<dyn crate::helper::Helper>) -> Bed {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path().join("pc"), dir.path().join("helper"), Box::new(FakeMachine), helper, Box::new(FakeFetch));
        Bed { dir, app }
    }
}

/// A helper that knows which devices are paired, with an empty shelf, and nothing else.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct PairedHelper(pub Arc<Mutex<Option<Vec<String>>>>);

#[cfg(test)]
impl crate::helper::Helper for PairedHelper {
    fn ask(&self, job: &crate::helper::Job) -> Result<Value, String> {
        match (job, &*self.0.lock().unwrap()) {
            (crate::helper::Job::Paired {}, Some(devices)) => Ok(json!(devices)),
            (crate::helper::Job::Shelf {}, _) => Ok(json!({})),
            _ => Err("The helper does not answer.".into()),
        }
    }
}
