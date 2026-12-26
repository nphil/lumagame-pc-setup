//! The service's knowledge and what can be done with it, the same for the page, the API and MCP. Nothing here
//! takes a path, a command or an address from outside.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::Engine;
use bytes::Bytes;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::auth::{FirstCode, Keys};
use crate::helper::update::{Finished, Status as Updates};
use crate::helper::{ArtKind, Helper, Job, LibGame, StreamState, image_type};
use crate::parts::{self, Facts, Frames, Remembered};
use crate::sample::{Signal, Watch};
use crate::shelf::{Action, Job as Doing, Newer, Shelf, Told, Tool};
use crate::store::{self, Journal, Undo, log, now_ms};
use crate::types::*;
use crate::versions::{self, Fetch};

/// How long Punktfunk's list of paired devices is taken at its word.
const PAIRED_KEPT: Duration = Duration::from_secs(60);
/// A certificate that is not in the list has it read again, but not more often than this, so that a TV that was
/// just paired need not wait out the minute.
const PAIRED_AGAIN: Duration = Duration::from_secs(5);

/// The PC itself, as far as an account without rights can read it.
pub trait Machine: Send + Sync {
    fn name(&self) -> String;
    fn addresses(&self) -> Vec<IpAddr>;
    fn card(&self) -> Option<Card>;
    fn driver(&self) -> Option<String>;
    fn firmware(&self) -> Option<String>;
    fn processor(&self) -> Processor;
    fn memory(&self) -> Memory;
}

#[derive(Serialize, Deserialize, Default)]
pub struct Settings {
    /// The name shown; the computer's own when absent.
    pub pc_name: Option<String>,
    /// Further names the PC is reached by, such as the one the home route gives it.
    #[serde(default)]
    pub names: Vec<String>,
}

/// The names given to `lumapc setup` as `--name <hostname>`, each checked: they decide which requests are
/// answered.
#[cfg(any(windows, test))]
pub fn names_from(arguments: &[String]) -> Result<Vec<String>, String> {
    let ok = |name: &str| !name.is_empty() && name.len() <= 253 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    arguments
        .chunks(2)
        .map(|pair| match pair {
            [flag, name] if flag == "--name" && ok(name) => Ok(name.clone()),
            [flag, name] if flag == "--name" => Err(format!("\"{name}\" is not a host name.")),
            _ => Err("setup takes only `--name <hostname>`, as often as needed.".into()),
        })
        .collect()
}

/// Adds the names that are missing to `names` in the settings file and leaves everything else in it.
#[cfg(any(windows, test))]
pub fn add_names(file: &std::path::Path, names: &[String]) -> Result<(), String> {
    let cannot = |why: &dyn std::fmt::Display| format!("{} cannot be changed: {why}", file.display());
    let mut settings: serde_json::Value = match std::fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| cannot(&e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::json!({ "pc_name": null }),
        Err(e) => return Err(cannot(&e)),
    };
    let list = settings.as_object_mut().ok_or_else(|| cannot(&"it is not a set of settings"))?.entry("names").or_insert_with(|| serde_json::json!([]));
    let list = list.as_array_mut().ok_or_else(|| cannot(&"`names` is not a list"))?;
    for name in names {
        if !list.iter().any(|have| have.as_str().is_some_and(|have| have.eq_ignore_ascii_case(name))) {
            list.push(name.as_str().into());
        }
    }
    store::save(file, &settings).map_err(|e| cannot(&e))
}

/// What went wrong, with the status the API answers it with.
#[derive(Debug, PartialEq)]
pub struct Fail(pub u16, pub String);

fn fail<T>(status: u16, why: impl Into<String>) -> Result<T, Fail> {
    Err(Fail(status, why.into()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewIdea {
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub gain: String,
    #[serde(default)]
    pub cost: String,
    pub advice: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub part: Option<String>,
    #[serde(default)]
    pub change: Option<IdeaChange>,
}

const IDEAS: usize = 200;
const LISTENERS: usize = 16;
const ASK_AGAIN: Duration = Duration::from_secs(60);

struct Listener {
    device: String,
    admin: bool,
    to: mpsc::Sender<Bytes>,
    /// What was last sent of each, so that only news is sent.
    sent: HashMap<&'static str, u64>,
}

impl Listener {
    fn send(&mut self, event: &'static str, body: &str) -> bool {
        let mut hasher = DefaultHasher::new();
        body.hash(&mut hasher);
        let hash = hasher.finish();
        if self.sent.insert(event, hash) == Some(hash) {
            return true;
        }
        // A listener that does not keep up is let go; its page connects again.
        self.to.try_send(Bytes::from(format!("event: {event}\ndata: {body}\n\n"))).is_ok()
    }
}

type Cache<T> = Mutex<Option<(Instant, T)>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The version Undo would bring back: the one an update put aside, while that update's is still in use. The PC's setup puts in newer ones too.
fn before(updates: &Updates, part: &Part) -> Option<String> {
    let kept = updates.kept.get(&part.id)?;
    versions::same(part.installed.as_deref()?, &kept.instead_of).then(|| kept.version.clone())
}

/// The kept value while it is young enough, else a new one; the old one stands when there is no new one.
fn cached<T: Clone>(cache: &Cache<T>, young: Duration, make: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let mut kept = lock(cache);
    if let Some((at, value)) = kept.as_ref()
        && at.elapsed() < young
    {
        return Ok(value.clone());
    }
    match make() {
        Ok(value) => {
            *kept = Some((Instant::now(), value.clone()));
            Ok(value)
        }
        Err(why) => kept.as_ref().map(|(_, v)| v.clone()).ok_or(why),
    }
}

pub struct App {
    pub machine: Box<dyn Machine>,
    pub helper: Box<dyn Helper>,
    pub fetch: Box<dyn Fetch>,
    folder: PathBuf,
    /// Where the helper leaves the hash of a first code.
    helper_folder: PathBuf,
    settings: Settings,
    pub keys: Mutex<Keys>,
    journal: Mutex<Journal>,
    ideas: Mutex<Vec<Idea>>,
    known: Mutex<Remembered>,
    addresses: Cache<Vec<IpAddr>>,
    /// The fingerprints Punktfunk has paired, and when they were asked for.
    paired: Cache<Vec<String>>,
    now: Cache<Now>,
    facts: Cache<Facts>,
    games: Cache<Vec<LibGame>>,
    listeners: Mutex<Vec<Listener>>,
    /// One change at a time, so that the journal says what happened.
    changing: Mutex<()>,
    asked_again: Mutex<Option<Instant>>,
    /// How updates stand, as the helper last said.
    updates: Mutex<Updates>,
    /// One look at them at a time, so that each finished one is noted once.
    following: Mutex<()>,
    pub update_started: Signal,
    pub watch: Watch,
}

pub fn way_of(id: &str) -> Way {
    let (name, line) = match id {
        "quick" => ("Quick", "Reacts quickest, softer"),
        "120" => ("Smooth", "120 fps, reacts later"),
        "rt" => ("Maximum graphics", "Ray tracing, reacts later"),
        _ => ("Sharp", "Reacts quickly"),
    };
    Way { id: id.into(), name: name.into(), line: line.into() }
}

/// A game's id as one part of an address.
fn encode(id: &str) -> String {
    id.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~:".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn art_name(kind: ArtKind) -> &'static str {
    match kind {
        ArtKind::Portrait => "portrait",
        ArtKind::Hero => "hero",
        ArtKind::Logo => "logo",
    }
}

fn game(lib: &LibGame) -> Game {
    let mut art = Art::default();
    for &kind in &lib.art {
        let url = Some(format!("/api/v1/games/{}/{}", encode(&lib.id), art_name(kind)));
        match kind {
            ArtKind::Portrait => art.portrait = url,
            ArtKind::Hero => art.hero = url,
            ArtKind::Logo => art.logo = url,
        }
    }
    let size = match lib.size {
        Some(s) => Size {
            wanted: Some(s.wanted),
            drawn: s.drawn,
            state: if s.right { "right" } else { "small" }.into(),
        },
        None => Size { wanted: None, drawn: None, state: "unknown".into() },
    };
    Game {
        id: lib.id.clone(),
        title: lib.title.clone(),
        store: lib.store.clone(),
        engine: lib.engine.clone(),
        art,
        last_played: lib.last_played,
        ways: lib.ways.iter().map(|w| way_of(w)).collect(),
        size,
        part: lib.longshot.as_ref().map(|_| "longshot".into()),
        settings: Vec::new(),
    }
}

impl App {
    pub fn new(folder: PathBuf, helper_folder: PathBuf, machine: Box<dyn Machine>, helper: Box<dyn Helper>, fetch: Box<dyn Fetch>) -> Arc<App> {
        Arc::new(App {
            settings: store::load(&folder.join("settings.json")),
            keys: Mutex::new(Keys::open(folder.join("devices.json"))),
            journal: Mutex::new(Journal::open(folder.join("changes.jsonl"))),
            ideas: Mutex::new(store::load(&folder.join("ideas.json"))),
            known: Mutex::new(store::load(&folder.join("checked.json"))),
            folder,
            helper_folder,
            machine,
            helper,
            fetch,
            addresses: Mutex::new(None),
            paired: Mutex::new(None),
            now: Mutex::new(None),
            facts: Mutex::new(None),
            games: Mutex::new(None),
            listeners: Mutex::new(Vec::new()),
            changing: Mutex::new(()),
            asked_again: Mutex::new(None),
            updates: Mutex::default(),
            following: Mutex::new(()),
            update_started: Signal::default(),
            watch: Watch::default(),
        })
    }

    /// Every name a request may be addressed to.
    pub fn names(&self) -> Vec<String> {
        let computer = self.machine.name();
        let addresses = cached(&self.addresses, Duration::from_secs(60), || Ok(self.machine.addresses())).unwrap_or_default();
        let mut names = vec![format!("{computer}.local"), computer, "localhost".into(), "127.0.0.1".into(), "::1".into()];
        names.extend(addresses.iter().map(IpAddr::to_string));
        names.extend(self.settings.names.iter().cloned());
        names
    }

    /// Whether Punktfunk has paired the device with this certificate.
    pub fn paired(&self, fingerprint: &str) -> bool {
        self.paired_at(fingerprint, Instant::now())
    }

    fn paired_at(&self, fingerprint: &str, now: Instant) -> bool {
        let listed = |list: &[String]| list.iter().any(|p| p == fingerprint);
        let mut kept = lock(&self.paired);
        if let Some((at, list)) = kept.as_ref() {
            let age = now.saturating_duration_since(*at);
            if age < PAIRED_AGAIN || (age < PAIRED_KEPT && listed(list)) {
                return listed(list);
            }
        }
        // Without an answer the list is empty: nobody gets in this way.
        let list: Vec<String> = self.ask(Job::Paired {}).unwrap_or_default();
        let found = listed(&list);
        *kept = Some((now, list));
        found
    }

    pub fn first_code(&self) -> Option<FirstCode> {
        serde_json::from_slice(&std::fs::read(self.helper_folder.join("first.json")).ok()?).ok()
    }

    fn ask<T: DeserializeOwned>(&self, job: Job) -> Result<T, String> {
        serde_json::from_value(self.helper.ask(&job)?).map_err(|_| "The part of LumaGame that changes things answered oddly.".into())
    }

    fn library(&self, young: Duration) -> Result<Vec<LibGame>, String> {
        cached(&self.games, young, || self.ask(Job::Library {}))
    }

    pub fn games(&self) -> Result<Vec<Game>, Fail> {
        let library = self.library(Duration::from_secs(5)).map_err(|why| Fail(409, why))?;
        Ok(library.iter().map(game).collect())
    }

    pub fn art(&self, id: &str, kind: ArtKind) -> Result<(&'static str, Vec<u8>), Fail> {
        #[derive(Deserialize)]
        struct Picture {
            data: String,
        }
        let picture: Picture = self.ask(Job::Art { id: id.into(), kind }).map_err(|why| Fail(404, why))?;
        let bytes = base64::engine::general_purpose::STANDARD.decode(picture.data).map_err(|_| Fail(409, "That picture cannot be read.".into()))?;
        let kind = image_type(&bytes).ok_or_else(|| Fail(409, "That picture is not an image.".into()))?;
        Ok((kind, bytes))
    }

    /// Reads the PC as it is at this moment.
    fn read_now(&self, before: Option<&Now>) -> Now {
        let at = now_ms();
        let state: StreamState = self.ask(Job::StreamStatus {}).unwrap_or_default();
        let playing = state.playing.map(|played| {
            let library = self.library(Duration::from_secs(300)).unwrap_or_default();
            let found = |id: &str| library.iter().find(|g| g.id == id);
            let (game, way) = match played.game.rsplit_once('-') {
                Some((base, way @ ("quick" | "120" | "rt"))) if found(base).is_some() => (base.to_string(), way.to_string()),
                _ => (played.game.clone(), String::new()),
            };
            let title = found(&game).map_or(played.title, |g| g.title.clone());
            let mut since = at.saturating_sub(played.uptime_s * 1000);
            // Punktfunk counts whole seconds; the start must not move with every look.
            if let Some(old) = before.and_then(|n| n.playing.as_ref())
                && old.game == game
                && old.since.abs_diff(since) < 5000
            {
                since = old.since;
            }
            Playing { game, title, way, since, on: played.client }
        });
        Now {
            at,
            pc: PcInfo { name: self.settings.pc_name.clone().unwrap_or_else(|| self.machine.name()), awake: true },
            game: playing.is_some().then_some(FrameRate { fps: None, shown: state.shown }),
            playing,
            stream: state.stream,
            card: self.machine.card(),
            processor: self.machine.processor(),
            memory: self.machine.memory(),
        }
    }

    /// Takes a new reading and tells the listeners.
    pub fn sample(&self) -> Now {
        let now = {
            let mut kept = lock(&self.now);
            let now = self.read_now(kept.as_ref().map(|(_, n)| n));
            *kept = Some((Instant::now(), now.clone()));
            now
        };
        self.publish("now", &now);
        now
    }

    /// `/now`: the sampler's reading while it is fresh.
    pub fn now(&self) -> Now {
        self.watch.asked();
        if let Some((at, now)) = lock(&self.now).as_ref()
            && at.elapsed() < Duration::from_millis(1500)
        {
            return now.clone();
        }
        self.sample()
    }

    fn facts(&self, young: Duration) -> Facts {
        cached(&self.facts, young, || {
            let card = self.machine.card();
            let stream: StreamState = self.ask(Job::StreamStatus {}).unwrap_or_default();
            let library = self.library(Duration::from_secs(60)).unwrap_or_default();
            #[derive(Deserialize)]
            struct Switched {
                on: bool,
            }
            Ok(Facts {
                card: card.map(|c| c.name),
                driver: self.machine.driver(),
                firmware: self.machine.firmware(),
                stream: stream.version,
                frames: self.ask::<Frames>(Job::Frames { on: None }).ok(),
                shader_store: self.ask::<Switched>(Job::ShaderStore { on: None }).ok().map(|s| s.on),
                dark_desk: self.ask::<Switched>(Job::DarkDesk { on: None }).ok().map(|s| s.on),
                longshot: library.iter().find_map(|g| Some((g.id.clone(), g.longshot.clone()?))),
                scaling: library.iter().find_map(|g| g.scaling.clone()),
            })
        })
        .unwrap_or_default()
    }

    pub fn parts(&self) -> Vec<Part> {
        let facts = self.facts(Duration::from_secs(5));
        let mut known = lock(&self.known);
        let (mut parts, learnt) = parts::list(&facts, &mut known, now_ms());
        if learnt {
            self.save("checked.json", &*known);
        }
        drop(known);
        let updates = lock(&self.updates);
        for part in &mut parts {
            if before(&updates, part).is_some() {
                part.can.push("undo".into());
            }
            part.progress = updates.running.as_ref().filter(|r| r.part == part.id).map(|r| r.progress.clone());
            part.failed = updates.failed.get(&part.id).cloned();
        }
        parts
    }

    fn save<T: Serialize>(&self, name: &str, value: &T) {
        if let Err(e) = store::save(&self.folder.join(name), value) {
            log(&format!("{name} could not be written: {e}"));
        }
    }

    /// Asks the release lists that were not heard from today, or all with `again`. Never while a game is
    /// played: nothing may take from it.
    pub fn check_newest(&self, again: bool) -> bool {
        const DAY: u64 = 24 * 3600 * 1000;
        if self.ask::<StreamState>(Job::StreamStatus {}).is_ok_and(|s| s.playing.is_some()) {
            return false;
        }
        let facts = self.facts(Duration::from_secs(5));
        let due: Vec<_> = {
            let known = lock(&self.known);
            parts::ALL
                .iter()
                .filter_map(|m| Some((m.id(), m.source(&facts)?)))
                .filter(|(id, _)| again || known.get(*id).and_then(|k| k.checked).is_none_or(|at| now_ms().saturating_sub(at) >= DAY))
                .collect()
        };
        // The list is not held while the sources are asked.
        let found: Vec<_> = due
            .into_iter()
            .filter_map(|(id, source)| match versions::newest_of(&source, &*self.fetch) {
                Ok(version) => Some((id, version)),
                Err(why) => {
                    log(&format!("the newest {id} is not known: {why}"));
                    None
                }
            })
            .collect();
        if !found.is_empty() {
            let mut known = lock(&self.known);
            for (id, version) in found {
                let known = known.entry(id.to_string()).or_default();
                known.newest = Some(version);
                known.checked = Some(now_ms());
            }
            self.save("checked.json", &*known);
            drop(known);
            self.publish_parts();
        }
        true
    }

    /// The same on somebody's wish, at most once a minute.
    pub fn check_again(&self) -> Result<Vec<Part>, Fail> {
        {
            let mut last = lock(&self.asked_again);
            if last.is_some_and(|at| at.elapsed() < ASK_AGAIN) {
                return fail(429, "The newest versions were asked for a moment ago.");
            }
            *last = Some(Instant::now());
        }
        if !self.check_newest(true) {
            return fail(409, "Not while a game is played.");
        }
        Ok(self.parts())
    }

    pub fn changes(&self) -> Vec<Change> {
        lock(&self.journal).list()
    }

    fn record(&self, by: &str, what: String, detail: Option<String>, from: &str, to: &str, back: Option<Undo>) -> Result<(), Fail> {
        let change = Change { id: String::new(), at: now_ms(), what, detail, by: by.into(), from: from.into(), to: to.into(), brought: None, undo: true };
        log(&format!("{by} changed {}: {from} to {to}", change.what));
        lock(&self.journal).add(change, back).map_err(|e| Fail(500, format!("The change was made but could not be noted: {e}.")))?;
        Ok(())
    }

    /// After a change, what is kept of the PC is out of date.
    fn changed(&self) {
        *lock(&self.facts) = None;
        *lock(&self.games) = None;
        self.publish_changes();
        self.publish_slow();
    }

    pub fn part_action(&self, by: &str, id: &str, action: &str) -> Result<(), Fail> {
        let Some(module) = parts::module(id) else { return fail(404, "There is no such part.") };
        let on = match action {
            "on" => true,
            "off" => false,
            _ => return fail(404, "That cannot be done with a part."),
        };
        let Some(switch) = module.switch(on) else { return fail(409, "This part cannot be switched on or off.") };
        let _one = lock(&self.changing);
        *lock(&self.facts) = None;
        let Some(look) = module.look(&self.facts(Duration::ZERO)) else { return fail(409, "This PC does not have that yet.") };
        if look.off != on {
            return Ok(());
        }
        self.helper.ask(&switch.job).map_err(|why| Fail(409, why))?;
        let noted = self.record(by, switch.what.into(), Some(switch.detail.into()), switch.from, switch.to, Some(switch.back));
        self.changed();
        noted
    }

    /// What the PC keeps on its drives: Steam's games as the helper says them, the owner's own with what their
    /// part knows, and the other parts as tools.
    pub fn shelf(&self) -> Result<Told, Fail> {
        let shelf = self.ask(Job::Shelf {}).map_err(|why| Fail(409, why))?;
        Ok(self.told(shelf))
    }

    /// Does one thing about one game or tool; `seen` is the version the caller was shown for an update, `drive`
    /// where a new game goes.
    pub fn tend(&self, by: &str, id: &str, action: Action, seen: Option<&str>, drive: Option<String>) -> Result<Told, Fail> {
        let tool = id.strip_prefix("tool:");
        // Longshot is the game Zelda on the shelf, never a tool.
        if tool == Some("longshot") {
            return fail(404, "There is no such tool.");
        }
        let zelda = tool.is_none() && self.facts(Duration::from_secs(5)).longshot.is_some_and(|(game, _)| game == id);
        if let Some(part) = tool.or(zelda.then_some("longshot")) {
            match action {
                Action::Update => self.update(by, part, Some(seen.ok_or_else(|| Fail(409, "Look again: no version was named.".into()))?))?,
                Action::Undo => self.update(by, part, None)?,
                _ => return fail(409, if zelda { "That cannot be done with this game." } else { "That cannot be done with a tool." }),
            }
            return self.shelf();
        }
        let job = Job::Tend { game: id.into(), action, drive, by: by.into() };
        let shelf = self.ask(job).map_err(|why| Fail(409, why))?;
        Ok(self.told(shelf))
    }

    fn with_own(&self, mut shelf: Shelf) -> Shelf {
        let parts = self.parts();
        let Some(part) = parts.iter().find(|p| p.id == "longshot") else { return shelf };
        let Some(kept) = shelf.games.iter_mut().find(|k| part.game.as_deref() == Some(k.id.as_str())) else { return shelf };
        let updates = lock(&self.updates);
        // What the program is able to update has `update` in `can` also while there is nothing newer.
        let newer = part.state == "update";
        let offers = |what: &str| part.can.iter().any(|c| c == what) && (what != "update" || newer);
        kept.version = part.installed.clone();
        kept.before = before(&updates, part);
        kept.failed = part.failed.clone();
        kept.newer = newer.then(|| Newer { version: part.newest.clone(), bytes: None });
        kept.job = updates.running.as_ref().filter(|r| r.part == "longshot").map(|r| Doing {
            action: if r.undo { Action::Undo } else { Action::Update },
            step: r.progress.step.clone(),
            percent: r.progress.percent,
            done: None,
            all: None,
            left: None,
        });
        if kept.job.is_none() {
            kept.can = [("update", Action::Update), ("undo", Action::Undo)].into_iter().filter(|(word, _)| offers(word)).map(|(_, action)| action).collect();
        }
        shelf
    }

    /// The shelf as it is told, with the other parts as tools.
    fn told(&self, shelf: Shelf) -> Told {
        let shelf = self.with_own(shelf);
        let parts = self.parts();
        let updates = lock(&self.updates);
        let mut tools = Vec::new();
        // Longshot is the game Zelda on the drives.
        for part in parts.iter().filter(|p| p.id != "longshot") {
            // A part that can be updated says so also when nothing is newer; an update is offered only while
            // something is.
            let newer = (part.state == "update").then(|| Newer { version: part.newest.clone(), bytes: None });
            let job = updates.running.as_ref().filter(|r| r.part == part.id).map(|r| Doing {
                action: if r.undo { Action::Undo } else { Action::Update },
                step: r.progress.step.clone(),
                percent: r.progress.percent,
                done: None,
                all: None,
                left: None,
            });
            let can = part
                .can
                .iter()
                .filter_map(|word| match word.as_str() {
                    "update" => newer.is_some().then_some(Action::Update),
                    "undo" => Some(Action::Undo),
                    _ => None,
                })
                .filter(|_| job.is_none())
                .collect();
            tools.push(Tool {
                id: format!("tool:{}", part.id),
                name: part.name.clone(),
                what: part.what.clone(),
                version: if part.state == "off" { Some("Off".into()) } else { part.installed.clone() },
                newer,
                before: before(&updates, part),
                minutes: part.minutes,
                can,
                job,
                failed: part.failed.clone(),
            });
        }
        // What is under way first, then what has something newer; the rest as the PC lists it.
        tools.sort_by_key(|tool| (tool.job.is_none(), tool.newer.is_none()));
        Told { shelf, tools }
    }

    /// Starts an update to the version the caller was shown, or with none takes the last one back. The helper
    /// goes on with it, and `follow_updates` tells how.
    pub fn update(&self, by: &str, id: &str, version: Option<&str>) -> Result<(), Fail> {
        if parts::module(id).is_none() {
            return fail(404, "There is no such part.");
        }
        let (part, by) = (id.to_string(), by.to_string());
        let job = match version {
            Some(version) => Job::Update { part, version: version.to_string(), by },
            None => Job::UndoUpdate { part, by },
        };
        self.helper.ask(&job).map_err(|why| Fail(409, why))?;
        // So that the answer shows it under way; the watcher goes on from here.
        let _ = self.follow_updates();
        self.update_started.raise();
        Ok(())
    }

    /// Takes over from the helper how updates stand, and notes what was finished in the list of changes.
    /// Returns whether one still runs.
    pub fn follow_updates(&self) -> Result<bool, String> {
        let _one = lock(&self.following);
        let updates: Updates = self.ask(Job::Updates {})?;
        let running = updates.running.is_some();
        for done in &updates.finished {
            self.note_update(done).map_err(|e| e.1)?;
        }
        let noted = updates.finished.last().map(|done| done.n);
        *lock(&self.updates) = updates;
        match noted {
            Some(upto) => {
                self.helper.ask(&Job::UpdatesSeen { upto })?;
                self.changed();
            }
            None => self.publish_parts(),
        }
        Ok(running)
    }

    fn note_update(&self, done: &Finished) -> Result<(), Fail> {
        let what = parts::module(&done.part).map_or(done.part.as_str(), |m| m.name());
        let back = Undo::Update { part: done.part.clone() };
        // Only the newest update of a part can be taken back.
        lock(&self.journal).retire(&back).map_err(|e| Fail(500, format!("The list of changes could not be written: {e}.")))?;
        let detail = if done.undo { "Update undone" } else { "Updated" };
        self.record(&done.by, what.into(), Some(detail.into()), &done.from, &done.to, (!done.undo).then_some(back))
    }

    /// Takes a change back, which is a change itself and can be taken back.
    pub fn undo(&self, by: &str, id: &str) -> Result<(), Fail> {
        let _one = lock(&self.changing);
        let Some((change, back)) = lock(&self.journal).back(id) else { return fail(409, "This change cannot be undone.") };
        let (job, forward) = match &back {
            Undo::ShaderStore { on } => (Job::ShaderStore { on: Some(*on) }, Undo::ShaderStore { on: !on }),
            Undo::Frames { on } => (Job::Frames { on: Some(*on) }, Undo::Frames { on: !on }),
            Undo::DarkDesk { on } => (Job::DarkDesk { on: Some(*on) }, Undo::DarkDesk { on: !on }),
            // The helper goes on with it, and it is noted once it is done.
            Undo::Update { part } => return self.update(by, part, None),
        };
        self.helper.ask(&job).map_err(|why| Fail(409, why))?;
        lock(&self.journal).undone(id).map_err(|e| Fail(500, format!("The change was undone but could not be noted: {e}.")))?;
        let noted = self.record(by, change.what, Some("Undone".into()), &change.to, &change.from, Some(forward));
        self.changed();
        noted
    }

    pub fn ideas(&self) -> Vec<Idea> {
        lock(&self.ideas).clone()
    }

    pub fn add_idea(&self, by: &str, new: NewIdea) -> Result<(), Fail> {
        let fits = |text: &str, most: usize| !text.trim().is_empty() && text.chars().count() <= most;
        if !fits(&new.title, 100) || !fits(&new.text, 2000) {
            return fail(400, "An idea needs a title of at most 100 and a text of at most 2000 characters.");
        }
        if new.gain.chars().count() > 200 || new.cost.chars().count() > 200 {
            return fail(400, "What an idea brings and costs takes at most 200 characters each.");
        }
        if !matches!(new.advice.as_str(), "do" | "wait") {
            return fail(400, "The advice on an idea is do or wait.");
        }
        if new.source.as_deref().is_some_and(|s| !s.starts_with("https://") || s.len() > 300 || !s.bytes().all(|b| b.is_ascii_graphic())) {
            return fail(400, "The source of an idea is a web address that starts with https://.");
        }
        if new.part.as_deref().is_some_and(|p| parts::module(p).is_none()) || new.change.as_ref().is_some_and(|c| c.game.len() > 200) {
            return fail(400, "There is no such part or game.");
        }
        let mut ideas = lock(&self.ideas);
        if ideas.len() >= IDEAS {
            // What was decided on goes first.
            let gone = ideas.iter().position(|i| i.state != "open").unwrap_or(0);
            ideas.remove(gone);
        }
        let next = 1 + ideas.iter().filter_map(|i| i.id.strip_prefix('i')?.parse::<u64>().ok()).max().unwrap_or(0);
        ideas.push(Idea {
            id: format!("i{next}"),
            at: now_ms(),
            by: by.into(),
            title: new.title,
            text: new.text,
            gain: new.gain,
            cost: new.cost,
            advice: new.advice,
            source: new.source,
            part: new.part,
            state: "open".into(),
            change: new.change,
        });
        self.save("ideas.json", &*ideas);
        drop(ideas);
        self.publish_ideas();
        Ok(())
    }

    pub fn decide_idea(&self, id: &str, state: &str) -> Result<(), Fail> {
        let mut ideas = lock(&self.ideas);
        let Some(idea) = ideas.iter_mut().find(|i| i.id == id) else { return fail(404, "There is no such idea.") };
        idea.state = state.into();
        self.save("ideas.json", &*ideas);
        drop(ideas);
        self.publish_ideas();
        Ok(())
    }

    /// Who is in, as `me` may see it.
    pub fn devices(&self, me: &str, admin: bool) -> Devices {
        let mut keys = lock(&self.keys);
        let mut inside = keys.list(me);
        if !admin {
            inside.retain(|d| d.me);
        }
        Devices { inside, asking: if admin { keys.asking(now_ms()) } else { Vec::new() } }
    }

    /// The events of one caller, starting with everything as it is now.
    pub fn listen(&self, device: &str, admin: bool) -> Result<mpsc::Receiver<Bytes>, Fail> {
        let (to, from) = mpsc::channel(LISTENERS);
        let mut listener = Listener { device: device.into(), admin, to, sent: HashMap::new() };
        let games = self.games().unwrap_or_default();
        for (event, body) in [
            ("now", json(&self.now())),
            ("parts", json(&self.parts())),
            ("games", json(&games)),
            ("changes", json(&self.changes())),
            ("ideas", json(&self.ideas())),
            ("devices", json(&self.devices(device, admin))),
        ] {
            listener.send(event, &body);
        }
        let mut listeners = lock(&self.listeners);
        listeners.retain(|l| !l.to.is_closed());
        if listeners.len() >= LISTENERS {
            return fail(429, "Too many pages are open.");
        }
        listeners.push(listener);
        drop(listeners);
        self.watch.asked();
        Ok(from)
    }

    pub fn listeners(&self) -> usize {
        let mut listeners = lock(&self.listeners);
        listeners.retain(|l| !l.to.is_closed());
        listeners.len()
    }

    /// Ends the streams of devices that are no longer in.
    pub fn drop_listeners(&self, gone: &str) {
        lock(&self.listeners).retain(|l| l.device != gone);
    }

    fn publish<T: Serialize>(&self, event: &'static str, value: &T) {
        let mut listeners = lock(&self.listeners);
        if listeners.is_empty() {
            return;
        }
        let body = json(value);
        listeners.retain_mut(|l| l.send(event, &body));
    }

    pub fn publish_devices(&self) {
        let watching: HashSet<(String, bool)> = lock(&self.listeners).iter().map(|l| (l.device.clone(), l.admin)).collect();
        for (device, admin) in watching {
            let body = json(&self.devices(&device, admin));
            lock(&self.listeners).retain_mut(|l| l.device != device || l.admin != admin || l.send("devices", &body));
        }
    }

    fn publish_parts(&self) {
        if self.listeners() > 0 {
            self.publish("parts", &self.parts());
        }
    }

    fn publish_changes(&self) {
        self.publish("changes", &self.changes());
    }

    fn publish_ideas(&self) {
        self.publish("ideas", &self.ideas());
    }

    pub fn publish_slow(&self) {
        if self.listeners() == 0 {
            return;
        }
        self.publish("parts", &self.parts());
        if let Ok(games) = self.games() {
            self.publish("games", &games);
        }
    }
}

pub fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| Value::Null.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(String::from).collect()
    }

    #[test]
    fn a_paired_tv_is_taken_at_punktfunks_word_for_a_minute() {
        let helper = crate::fake::PairedHelper::default();
        let bed = crate::fake::Bed::with_helper(Box::new(helper.clone()));
        let punktfunk = |devices: Option<&[&str]>| *helper.0.lock().unwrap() = devices.map(|d| d.iter().map(|d| d.to_string()).collect());
        let start = Instant::now();
        let paired = |second| bed.app.paired_at("aa", start + Duration::from_secs(second));

        assert!(!paired(0), "the helper does not answer");
        punktfunk(Some(&["aa"]));
        assert!(!paired(4), "not asked again so soon");
        assert!(paired(5));
        punktfunk(Some(&[]));
        assert!(paired(64), "kept for a minute");
        assert!(!paired(65), "unpaired");
        punktfunk(Some(&["aa"]));
        assert!(paired(70));
        punktfunk(None);
        assert!(!paired(130), "the helper stopped answering");
    }

    #[test]
    fn zelda_is_offered_an_update_only_while_a_newer_one_is_known() {
        let bed = crate::fake::Bed::new();
        let id = bed.app.parts().into_iter().find(|p| p.id == "longshot").and_then(|p| p.game).unwrap();
        let shown = |newest: &str| {
            lock(&bed.app.known).get_mut("longshot").unwrap().newest = Some(newest.into());
            let game = crate::shelf::Kept { id: id.clone(), ..Default::default() };
            let zelda = bed.app.with_own(Shelf { games: vec![game], ..Default::default() }).games.remove(0);
            (zelda.version.unwrap(), zelda.newer.and_then(|n| n.version), zelda.can)
        };
        assert_eq!(shown("4.3.1"), ("4.3.0".into(), Some("4.3.1".into()), vec![Action::Update]));
        assert_eq!(shown("4.3.0"), ("4.3.0".into(), None, Vec::new()));
    }

    #[test]
    fn setup_takes_host_names_and_nothing_else() {
        assert_eq!(names_from(&[]), Ok(Vec::new()));
        assert_eq!(names_from(&words("--name pc.example.net --name Pc-2")), Ok(words("pc.example.net Pc-2")));
        let long = "a".repeat(254);
        for bad in ["--name", "--name a/b", "--name a:80", "--name https://a", "--name ", "--naam a", "a", &format!("--name {long}")] {
            assert!(names_from(&words(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_name_is_added_once_and_the_rest_of_the_settings_stays() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"pc_name":"Den","names":["a.lan"],"later":{"x":1}}"#).unwrap();
        add_names(&file, &words("A.LAN pc.example.net")).unwrap();
        let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(kept, serde_json::json!({ "pc_name": "Den", "names": ["a.lan", "pc.example.net"], "later": { "x": 1 } }));

        add_names(&dir.path().join("new.json"), &words("b.lan")).unwrap();
        assert_eq!(store::load::<Settings>(&dir.path().join("new.json")).names, ["b.lan"]);
        std::fs::write(&file, "not settings").unwrap();
        assert!(add_names(&file, &words("c.lan")).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "not settings", "what cannot be read is not written over");
    }
}
