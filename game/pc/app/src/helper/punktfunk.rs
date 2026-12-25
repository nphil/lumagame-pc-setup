//! What the helper reads of Punktfunk, and hands on: its library, of its state only what `/now` shows, and of
//! the paired devices their certificate fingerprints.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ArtKind, System};
use crate::types::{Millis, Stream};

/// Endings of a game's id that are another way to play it.
const WAYS: [&str; 3] = ["quick", "120", "rt"];
/// What stands before the command of a way that Lossless Scaling makes, and then where that is (game/pc/smooth.cs).
const SCALED: &str = "LUMAGAME_SMOOTH=";
/// Where Punktfunk serves the pictures of its library.
const SERVED: &str = "/api/v1/library/art/";
/// Punktfunk notes what it encoded every 10 s while it streams.
const NOTE_FRESH: Millis = 30_000;
const ANSWER: usize = 8 << 20;

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct StreamState {
    pub version: Option<String>,
    pub playing: Option<Played>,
    pub stream: Option<Stream>,
    /// Pictures a second that reach the stream.
    pub shown: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Played {
    pub game: String,
    pub title: String,
    pub client: String,
    pub uptime_s: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LibGame {
    pub id: String,
    pub title: String,
    pub store: String,
    pub engine: Option<String>,
    pub art: Vec<ArtKind>,
    pub last_played: Option<Millis>,
    pub ways: Vec<String>,
    pub size: Option<Drawn>,
    /// The version of the Longshot the game is started with, when it is.
    pub longshot: Option<String>,
    /// That of the Lossless Scaling that makes its smooth way, when one does.
    pub scaling: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub wanted: [u32; 2],
    /// Not known when only the picture says that it is smaller.
    pub drawn: Option<[u32; 2]>,
    pub right: bool,
}

#[derive(Deserialize)]
pub(super) struct Title {
    pub id: String,
    #[serde(default)]
    store: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    art: Pictures,
    #[serde(default)]
    launch: Option<Launch>,
    #[serde(default)]
    stats: Option<Stats>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    role: Option<String>,
}

#[derive(Deserialize, Default)]
struct Pictures {
    #[serde(default)]
    portrait: Option<String>,
    #[serde(default)]
    hero: Option<String>,
    #[serde(default)]
    logo: Option<String>,
}

#[derive(Deserialize)]
struct Launch {
    #[serde(default)]
    args: Option<Vec<Arg>>,
}

#[derive(Deserialize)]
struct Arg {
    #[serde(default)]
    value: String,
}

#[derive(Deserialize)]
struct Stats {
    #[serde(default)]
    last_played_unix_ms: u64,
}

impl Title {
    fn is_game(&self) -> bool {
        !self.hidden && self.role.as_deref().is_none_or(|r| r == "game")
    }

    /// Only what Punktfunk itself serves; an address anywhere else is not fetched by the system.
    pub fn picture(&self, kind: ArtKind) -> Option<&str> {
        let url = match kind {
            ArtKind::Portrait => &self.art.portrait,
            ArtKind::Hero => &self.art.hero,
            ArtKind::Logo => &self.art.logo,
        };
        url.as_deref().filter(|u| u.starts_with(SERVED) && !u.contains("..") && u.len() <= 512 && u.bytes().all(|b| b.is_ascii_graphic()))
    }

    /// The words `play.exe` starts it with (game/pc/games/game.ts).
    fn words(&self) -> Vec<&str> {
        self.launch.as_ref().and_then(|l| l.args.as_ref()).map(|a| a.iter().map(|a| a.value.as_str()).collect()).unwrap_or_default()
    }
}

fn base_of<'a>(titles: &'a [Title], id: &'a str) -> Option<(&'a str, &'a str)> {
    let (base, ending) = id.rsplit_once('-')?;
    (WAYS.contains(&ending) && titles.iter().any(|t| t.id == base && t.is_game())).then_some((base, ending))
}

/// The ways a game can be played: the usual one, and those listed beside it.
fn ways_of(titles: &[Title], game: &str) -> Option<Vec<String>> {
    if !titles.iter().any(|t| t.id == game && t.is_game()) || base_of(titles, game).is_some() {
        return None;
    }
    let mut ways = vec![String::new()];
    ways.extend(WAYS.iter().filter(|w| titles.iter().any(|t| t.is_game() && t.id == format!("{game}-{w}"))).map(|w| w.to_string()));
    Some(ways)
}

/// How the library starts Longshot: the program of one of its versions, the player's profile and the words of
/// the environment (game/pc/games/known.ts).
pub(super) struct LongshotStart {
    pub program: PathBuf,
    pub profile: Option<PathBuf>,
    pub env: Vec<(String, String)>,
}

fn is_longshot(program: &Path) -> bool {
    file_name(program).eq_ignore_ascii_case("Longshot.exe")
}

pub(super) fn longshot_start(titles: &[Title]) -> Option<LongshotStart> {
    titles.iter().filter(|t| t.is_game() && base_of(titles, &t.id).is_none()).find_map(|t| {
        let words = t.words();
        let at = words.iter().position(|w| !w.contains('='))?;
        let program = PathBuf::from(words[at]);
        if !is_longshot(&program) {
            return None;
        }
        // `LUMAGAME_…` words are `play.exe`'s own.
        let env = words[..at].iter().filter_map(|w| w.split_once('=')).filter(|(name, _)| !name.starts_with("LUMAGAME_"));
        let mut rest = words[at + 1..].iter();
        let profile = rest.find(|w| **w == "--profile").and_then(|_| rest.next()).map(PathBuf::from);
        Some(LongshotStart { program, profile, env: env.map(|(name, value)| (name.to_string(), value.to_string())).collect() })
    })
}

/// The launcher's `versions` folder a version's program lies in, one folder down.
pub(super) fn versions_of(program: &Path) -> Option<&Path> {
    program.parent()?.parent().filter(|folder| file_name(folder).eq_ignore_ascii_case("versions"))
}

/// The version a look at the library starts next: the newest build, as game/pc/games/known.ts chooses. A folder
/// whose name begins with a dot is being made or was set aside.
pub(super) fn newest_built(versions: &Path) -> Option<PathBuf> {
    let built = |version: &Path| {
        let builds = std::fs::read_dir(version.join("builds")).ok()?;
        builds.filter_map(Result::ok).filter_map(|b| b.path().join("longshot-game.exe").metadata().ok()?.modified().ok()).max()
    };
    std::fs::read_dir(versions)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|entry| Some((built(&entry.path())?, entry.path())))
        .max()
        .map(|(_, version)| version)
}

/// A game of the library as the shelf needs it.
pub struct Entry {
    pub id: String,
    pub title: String,
    /// The program a game of the owner's own is started by.
    pub program: Option<PathBuf>,
    /// The folder of Longshot's launcher, when it is started from one of its versions.
    pub launcher: Option<PathBuf>,
}

pub(super) fn entries(titles: &[Title]) -> Vec<Entry> {
    titles
        .iter()
        .filter(|t| t.is_game() && base_of(titles, &t.id).is_none())
        .map(|t| {
            let words = t.words();
            let program = (words.first() != Some(&"steam")).then(|| words.iter().find(|w| !w.contains('=')).map(PathBuf::from)).flatten();
            let launcher = program.as_deref().filter(|p| is_longshot(p)).and_then(versions_of).and_then(Path::parent).map(Path::to_path_buf);
            Entry { id: t.id.clone(), title: t.title.clone(), program, launcher }
        })
        .collect()
}

pub(super) fn library(system: &dyn System) -> Result<Vec<Title>, String> {
    let body = system.punktfunk("/api/v1/library", ANSWER)?;
    serde_json::from_slice(&body).map_err(|_| "Punktfunk's list of games cannot be read.".to_string())
}

#[derive(Deserialize)]
struct Device {
    /// Lowercase hexadecimal SHA-256 of the device's certificate.
    fingerprint: String,
    #[serde(default)]
    expires_unix: Option<u64>,
}

/// The fingerprints of the devices that are paired for native streaming. Punktfunk keeps listing a device whose
/// access has run out, so those are left out here.
pub(super) fn paired(system: &dyn System) -> Result<Vec<String>, String> {
    let body = system.punktfunk("/api/v1/native/clients", ANSWER)?;
    let devices: Vec<Device> = serde_json::from_slice(&body).map_err(|_| "Punktfunk's list of paired devices cannot be read.".to_string())?;
    let now = system.now() / 1000;
    Ok(devices.into_iter().filter(|d| d.expires_unix.is_none_or(|at| at > now)).map(|d| d.fingerprint.to_ascii_lowercase()).collect())
}

#[derive(Deserialize)]
struct Sizes {
    wanted: [u32; 2],
    drawn: Option<[u32; 2]>,
    state: String,
}

pub(super) fn games(system: &dyn System, titles: &[Title]) -> Vec<LibGame> {
    let scaled = |t: &Title| t.words().iter().find_map(|w| w.strip_prefix(SCALED)).map(PathBuf::from);
    // The same one for all.
    let scaling = titles.iter().find_map(scaled).and_then(|p| system.file_version(&p));
    let sizes: BTreeMap<String, Value> = system.sizes().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    titles
        .iter()
        .filter(|t| t.is_game() && base_of(titles, &t.id).is_none())
        .map(|t| {
            let words = t.words();
            let (folder, program) = match words.as_slice() {
                ["steam", _, _, folder, ..] => (Some(PathBuf::from(folder)), None),
                words => {
                    let program = words.iter().find(|w| !w.contains('=')).map(PathBuf::from);
                    (program.as_deref().and_then(Path::parent).map(Path::to_path_buf), program)
                }
            };
            // The program says its version itself: its launcher calls the folder of each by a number of its own. The
            // one a start takes after the next look at the games is the newest, which may not be this one yet.
            let longshot = program.filter(|p| is_longshot(p)).and_then(|p| {
                let newest = versions_of(&p).and_then(newest_built).map(|version| version.join("Longshot.exe"));
                system.file_version(newest.as_deref().unwrap_or(&p))
            });
            let ways = ways_of(titles, &t.id).unwrap_or_else(|| vec![String::new()]);
            LibGame {
                id: t.id.clone(),
                title: t.title.clone(),
                store: t.store.clone(),
                // A program's own folder may lie below the game's: Unreal keeps its program three deep.
                engine: folder.and_then(|f| engine(&f, if words.first() == Some(&"steam") { 0 } else { 3 })),
                art: [ArtKind::Portrait, ArtKind::Hero, ArtKind::Logo].into_iter().filter(|&k| t.picture(k).is_some()).collect(),
                last_played: t.stats.as_ref().map(|s| s.last_played_unix_ms).filter(|&at| at > 0),
                ways,
                // One note that is not understood costs that game's alone.
                size: sizes.get(&t.id).and_then(|s| Sizes::deserialize(s).ok()).filter(|s| s.state == "right" || s.state == "small").map(|s| Drawn {
                    wanted: s.wanted,
                    drawn: s.drawn,
                    right: s.state == "right",
                }),
                longshot,
                scaling: titles.iter().any(|o| scaled(o).is_some() && base_of(titles, &o.id).is_some_and(|(base, _)| base == t.id)).then(|| scaling.clone()).flatten(),
            }
        })
        .collect()
}

/// The last part of a path, whichever way its slashes lean.
fn file_name(path: &Path) -> String {
    path.to_string_lossy().rsplit(['/', '\\']).next().unwrap_or("").to_string()
}

fn engine(folder: &Path, up: usize) -> Option<String> {
    folder.ancestors().take(up + 1).find_map(|at| {
        if at.join("Engine").join("Binaries").is_dir() {
            Some("Unreal".to_string())
        } else if at.join("UnityPlayer.dll").is_file() {
            Some("Unity".to_string())
        } else {
            None
        }
    })
}

#[derive(Deserialize)]
struct Status {
    #[serde(default)]
    video_streaming: bool,
    #[serde(default)]
    stream: Option<Video>,
    #[serde(default)]
    sessions: Vec<Session>,
    #[serde(default)]
    games: Vec<Running>,
}

#[derive(Deserialize)]
struct Video {
    width: u32,
    height: u32,
    fps: u32,
    #[serde(default)]
    bitrate_kbps: u32,
    #[serde(default)]
    codec: String,
}

#[derive(Deserialize)]
struct Session {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    hdr: bool,
    #[serde(default)]
    client_name: Option<String>,
    #[serde(default)]
    uptime_s: u64,
}

#[derive(Deserialize)]
struct Running {
    #[serde(default)]
    session_id: Option<u64>,
    #[serde(default)]
    client: String,
    #[serde(default)]
    app_id: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    state: String,
}

#[derive(Deserialize)]
struct Health {
    version: String,
}

pub(super) fn status(system: &dyn System) -> Result<StreamState, String> {
    let read = "Punktfunk's state cannot be read.";
    let health: Health = serde_json::from_slice(&system.punktfunk("/api/v1/health", 4096)?).map_err(|_| read.to_string())?;
    let status: Status = serde_json::from_slice(&system.punktfunk("/api/v1/status", ANSWER)?).map_err(|_| read.to_string())?;
    let playing = status.games.iter().find(|g| g.state != "exited").and_then(|g| {
        let session = status.sessions.iter().find(|s| s.id.is_some() && s.id == g.session_id).or(status.sessions.first());
        Some(Played {
            game: g.app_id.clone()?,
            title: g.title.clone(),
            client: session.and_then(|s| s.client_name.clone()).unwrap_or_else(|| g.client.clone()),
            uptime_s: session.map_or(0, |s| s.uptime_s),
        })
    });
    let note = status.video_streaming.then(|| system.punktfunk_log()).flatten().and_then(|log| last_note(&log, system.now()));
    let stream = status.stream.filter(|_| status.video_streaming).map(|v| Stream {
        width: v.width,
        height: v.height,
        fps: v.fps,
        hdr: status.sessions.first().is_some_and(|s| s.hdr),
        codec: v.codec.to_uppercase(),
        mbps: f64::from(v.bitrate_kbps) / 1000.0,
        encode_ms: note.and_then(|n| n.encode_ms),
    });
    Ok(StreamState { version: Some(health.version), playing, stream, shown: note.and_then(|n| n.shown) })
}

#[derive(Clone, Copy)]
struct Note {
    shown: Option<f64>,
    encode_ms: Option<f64>,
}

/// The newest `drive:` line of the log, when it is recent:
/// `<time> INFO … drive: win_ms=10003 published=1186 … enc_us mean=6600 max=…`.
fn last_note(log: &str, now: Millis) -> Option<Note> {
    let line = log.lines().rev().find(|l| l.contains("drive: win_ms="))?;
    let at = line.find(|c: char| c.is_ascii_digit()).and_then(|i| utc_ms(&line[i..]))?;
    if now.saturating_sub(at) > NOTE_FRESH {
        return None;
    }
    let after = |key: &str| line.split_once(key)?.1.split(|c: char| !c.is_ascii_digit()).next()?.parse::<f64>().ok();
    let window = after("win_ms=").filter(|&w| w > 0.0);
    let round = |v: f64| (v * 10.0).round() / 10.0;
    Some(Note {
        shown: after("published=").zip(window).map(|(n, w)| round(n * 1000.0 / w)),
        encode_ms: after("enc_us mean=").map(|us| round(us / 1000.0)),
    })
}

/// `YYYY-MM-DDTHH:MM:SS` in UTC as Unix time.
fn utc_ms(text: &str) -> Option<Millis> {
    let n = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, min, s) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    // Days from 1970-01-01, counting years from March so that the leap day comes last.
    let y = if m <= 2 { y - 1 } else { y };
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = y.div_euclid(400) * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from((days * 86_400 + h * 3600 + min * 60 + s) * 1000).ok()
}

#[cfg(test)]
mod tests {
    use super::super::tests::TestSystem;
    use super::*;

    #[test]
    fn utc_times_are_read() {
        assert_eq!(utc_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(utc_ms("2026-12-24T00:35:00.5Z"), Some(1_798_072_500_000));
        assert_eq!(utc_ms("2000-03-01T00:00:00"), Some(951_868_800_000));
    }

    #[test]
    fn only_what_now_shows_is_taken_from_punktfunks_state() {
        let mut system = TestSystem::new();
        system.answers.insert("/api/v1/health", br#"{"status":"ok","version":"0.49.0","abi_version":3}"#.to_vec());
        system.answers.insert(
            "/api/v1/status",
            br#"{"video_streaming":true,"pin_pending":false,"stream":{"width":3840,"height":2160,"fps":120,"bitrate_kbps":62400,"codec":"hevc"},
                "sessions":[{"id":4,"hdr":true,"client":"ab","client_name":"LumaGame TV","uptime_s":90}],
                "games":[{"session_id":4,"client":"ab","app_id":"steam:1","title":"Kena","state":"exited"},{"session_id":4,"client":"ab","app_id":"steam:2","title":"Zelda","state":"window"}]}"#
                .to_vec(),
        );
        // `TestSystem` says it is 1970-01-01T00:00:01.
        system.log = Some("1970-01-01T00:00:00.1Z  INFO pf: drive: win_ms=10000 published=1186 submits=1 enc_us mean=6600 max=9000 over=0\n".into());
        let state = status(&system).unwrap();
        let playing = state.playing.unwrap();
        assert_eq!((playing.game.as_str(), playing.client.as_str(), playing.uptime_s), ("steam:2", "LumaGame TV", 90));
        let stream = state.stream.unwrap();
        assert_eq!((stream.codec.as_str(), stream.mbps, stream.hdr, stream.encode_ms), ("HEVC", 62.4, true, Some(6.6)));
        assert_eq!(state.shown, Some(118.6));
    }

    #[test]
    fn of_the_paired_devices_only_the_fingerprints_of_those_still_let_in_are_told() {
        let mut system = TestSystem::new();
        assert!(paired(&system).is_err(), "Punktfunk does not answer");
        system.answers.insert(
            "/api/v1/native/clients",
            br#"[{"fingerprint":"AB12","name":"TV","grants":null,"expires_unix":null},{"fingerprint":"cd34","name":"Guest","expires_unix":1},{"fingerprint":"ef56","name":"Today","expires_unix":2}]"#.to_vec(),
        );
        // `TestSystem` says it is second 1.
        assert_eq!(paired(&system).unwrap(), ["ab12", "ef56"]);
    }

    #[test]
    fn an_old_note_says_nothing() {
        let log = "1970-01-01T00:00:00Z drive: win_ms=10000 published=600 enc_us mean=6600";
        assert!(last_note(log, 60_000).is_none());
        assert!(last_note("garbage", 0).is_none());
    }
}
