//! Updates and Undo, one at a time, in a thread of the helper's own. What is under way, what failed, what was
//! finished and which version is kept stand in `updates.json` in the helper's folder, so that a restart of
//! either service loses nothing. A download lands in `update` there, comes from the maker's own list, and is
//! used only when it is the file that list names.

pub mod frames;
pub mod longshot;
pub mod lumagame;
pub mod net;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Library, System, punktfunk};
use crate::store::{self, log};
use crate::types::{Millis, Progress};
use crate::versions;

/// Room that stays free beside a download.
const SPARE: u64 = 500 << 20;

/// What the service is told.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Status {
    pub running: Option<UnderWay>,
    /// Why a part's last update or undo did not work, until the next try.
    pub failed: BTreeMap<String, String>,
    /// What was done and is not yet in the list of changes.
    pub finished: Vec<Finished>,
    /// The version Undo would put back, by part.
    pub kept: BTreeMap<String, Before>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Before {
    pub version: String,
    /// The version Undo takes away again; when another one is in use by now, there is nothing to undo.
    pub instead_of: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UnderWay {
    pub part: String,
    pub progress: Progress,
    /// The version before is being put back.
    #[serde(default)]
    pub undo: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Finished {
    pub n: u64,
    pub part: String,
    pub from: String,
    pub to: String,
    pub by: String,
    pub undo: bool,
}

/// What a maker's list offers as its newest.
pub struct Offer {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    /// Whatever else the list says that putting it in needs.
    pub record: Value,
}

#[derive(Serialize, Deserialize, Clone)]
struct Running {
    part: String,
    from: String,
    to: String,
    by: String,
    undo: bool,
    since: Millis,
    /// A folder that is only half made until the update is done.
    half: Option<PathBuf>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Kept {
    #[serde(flatten)]
    before: Before,
    at: PathBuf,
}

#[derive(Serialize, Deserialize, Default)]
struct State {
    running: Option<Running>,
    failed: BTreeMap<String, String>,
    finished: Vec<Finished>,
    kept: BTreeMap<String, Kept>,
    next: u64,
}

/// How the work of a part ended.
pub enum Done {
    /// Done; where what it replaced is kept.
    Finished(Option<PathBuf>),
    /// The program is replacing itself and says later how that went.
    Later,
}

/// A part that can be updated.
trait Updatable: Sync {
    fn offer(&self, system: &dyn System) -> Result<Offer, String>;
    /// The version in use. What would keep an update from working is refused here already.
    fn installed(&self, run: &Run) -> Result<String, String>;
    /// Puts back what an undo set aside of this offer, where that is all still there, so nothing is fetched.
    fn again(&self, _: &Run, _: &Offer) -> Option<Result<Done, String>> {
        None
    }
    /// Puts the download in place of the one in use. A failure leaves that one as it was.
    fn put(&self, run: &Run, offer: &Offer, download: &Path) -> Result<Done, String>;
    /// Puts the one kept at `kept` back.
    fn back(&self, run: &Run, kept: &Path) -> Result<Done, String>;
}

fn updatable(part: &str) -> Option<&'static dyn Updatable> {
    match part {
        "frames" => Some(&frames::Frames),
        "longshot" => Some(&longshot::Longshot),
        "lumagame" => Some(&lumagame::LumaGame),
        _ => None,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) struct Updates {
    file: PathBuf,
    state: Mutex<State>,
    progress: Mutex<Progress>,
    /// One start at a time: the maker's list is read between the look at what runs and the note that it does.
    starting: Mutex<()>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

/// What the work on one part has at hand.
#[derive(Clone)]
pub(super) struct Run {
    pub system: Arc<dyn System>,
    updates: Arc<Updates>,
    one: Arc<Mutex<Library>>,
}

impl Run {
    pub fn new(system: Arc<dyn System>, updates: Arc<Updates>, one: Arc<Mutex<Library>>) -> Run {
        Run { system, updates, one }
    }

    /// Where a download and what is being put together lie; emptied after each run.
    pub fn folder(&self) -> PathBuf {
        self.system.private_folder().join("update")
    }

    /// Where the version before of a part is kept.
    pub fn keep(&self, part: &str) -> Result<PathBuf, String> {
        let folder = self.system.private_folder().join("kept").join(part);
        fs::create_dir_all(&folder).map_err(|e| format!("The version before cannot be kept: {e}."))?;
        Ok(folder)
    }

    /// Where the version before the one in use is kept.
    pub fn kept(&self, part: &str) -> Option<PathBuf> {
        lock(&self.updates.state).kept.get(part).map(|k| k.at.clone())
    }

    /// Keeps the helper's other jobs off the files while they are replaced.
    pub fn hold(&self) -> MutexGuard<'_, Library> {
        lock(&self.one)
    }

    pub fn step(&self, step: &str, percent: Option<u8>) {
        *lock(&self.updates.progress) = Progress { step: step.into(), percent };
    }

    /// Notes a folder to be removed should the helper be stopped before the run ends.
    pub fn half(&self, folder: &Path) {
        let mut state = lock(&self.updates.state);
        if let Some(running) = state.running.as_mut() {
            running.half = Some(folder.to_path_buf());
        }
        self.updates.save(&state);
    }

    /// Looked at again right before anything is replaced.
    pub fn unplayed(&self) -> Result<(), String> {
        if played(&*self.system) { Err("Somebody started to play, so nothing was changed.".into()) } else { Ok(()) }
    }
}

pub(super) fn played(system: &dyn System) -> bool {
    system.playing() || punktfunk::status(system).is_ok_and(|s| s.playing.is_some() || s.stream.is_some())
}

impl Updates {
    /// What was under way when the helper stopped did not finish, except where this program replaces itself.
    pub fn open(system: &dyn System) -> Updates {
        let file = system.private_folder().join("updates.json");
        let mut state: State = store::load(&file);
        let cut = state.running.take_if(|r| r.part != "lumagame");
        if let Some(cut) = &cut {
            state.failed.insert(cut.part.clone(), "It was cut off, so nothing was changed.".into());
        }
        let updates = Updates {
            file,
            state: Mutex::new(state),
            progress: Mutex::new(Progress { step: "Putting it in".into(), percent: None }),
            starting: Mutex::new(()),
            worker: Mutex::new(None),
        };
        if let Some(cut) = cut {
            updates.save(&lock(&updates.state));
            let _ = fs::remove_dir_all(system.private_folder().join("update"));
            // Should the player not be signed in yet, the next try of this version removes it.
            if let Some(half) = cut.half
                && let Ok(player) = system.player()
                && let Err(e) = player.act(&mut || fs::remove_dir_all(&half))
            {
                log(&format!("{} stays for now: {e}", half.display()));
            }
        }
        updates
    }

    fn save(&self, state: &State) {
        if let Err(e) = store::save(&self.file, state) {
            log(&format!("{} could not be written: {e}", self.file.display()));
        }
    }

    /// Starts the update of `part` to `version`, or with none its undo, and returns once the work is under way.
    pub fn start(self: &Arc<Self>, run: Run, part: &str, version: Option<&str>, by: &str) -> Result<(), String> {
        let one = updatable(part).ok_or("This part cannot be updated from here.")?;
        let busy = "Another update is running.";
        let _starting = self.starting.try_lock().map_err(|_| busy.to_string())?;
        if lock(&self.state).running.is_some() {
            return Err(busy.into());
        }
        if played(&*run.system) {
            return Err("Not while somebody plays.".into());
        }
        let kept = lock(&self.state).kept.get(part).cloned();
        let (from, to, work) = match version {
            Some(version) => {
                let offer = one.offer(&*run.system)?;
                if offer.version != version {
                    return Err("That is not the newest version any more. Look again.".into());
                }
                let from = one.installed(&run)?;
                if !versions::newer(&offer.version, &from) {
                    return Err("That version is there already.".into());
                }
                (from, offer.version.clone(), Work::Update(offer))
            }
            None => {
                let kept = kept.ok_or("There is no update to take back.")?;
                let from = one.installed(&run)?;
                if !versions::same(&from, &kept.before.instead_of) {
                    return Err("It was updated elsewhere since, so this cannot take it back.".into());
                }
                (from, kept.before.version, Work::Back(kept.at))
            }
        };
        {
            let mut state = lock(&self.state);
            state.failed.remove(part);
            state.running = Some(Running {
                part: part.into(),
                from: from.clone(),
                to: to.clone(),
                by: by.chars().take(100).collect(),
                undo: matches!(work, Work::Back(_)),
                since: run.system.now(),
                half: None,
            });
            self.save(&state);
        }
        run.step(if matches!(work, Work::Update(_)) { "Downloading" } else { "Putting it in" }, None);
        log(&format!("{part}: {from} to {to}"));
        *lock(&self.worker) = Some(std::thread::spawn(move || perform(&run, one, &work)));
        Ok(())
    }

    pub fn status(&self, run: &Run) -> Status {
        let replaced = lock(&self.state).running.clone().filter(|r| r.part == "lumagame");
        if let Some(running) = replaced
            && let Some(end) = lumagame::settle(run, &running.to, running.undo, running.since)
        {
            self.end(run, end);
        }
        let state = lock(&self.state);
        Status {
            running: state.running.as_ref().map(|r| UnderWay { part: r.part.clone(), progress: lock(&self.progress).clone(), undo: r.undo }),
            failed: state.failed.clone(),
            finished: state.finished.clone(),
            kept: state.kept.iter().map(|(part, k)| (part.clone(), k.before.clone())).collect(),
        }
    }

    /// The service has noted what was finished, up to this one.
    pub fn seen(&self, upto: u64) {
        let mut state = lock(&self.state);
        state.finished.retain(|f| f.n > upto);
        self.save(&state);
    }

    /// Writes down how the run ended.
    fn end(&self, run: &Run, end: Result<Option<PathBuf>, String>) {
        let mut state = lock(&self.state);
        let Some(running) = state.running.take() else { return };
        match end {
            Ok(kept) => {
                log(&format!("{}: {} is in", running.part, running.to));
                state.next += 1;
                let done = Finished { n: state.next, part: running.part.clone(), from: running.from.clone(), to: running.to.clone(), by: running.by, undo: running.undo };
                state.finished.push(done);
                match kept.filter(|_| !running.undo) {
                    Some(at) => {
                        log(&format!("{}: {} is kept, {} MB", running.part, running.from, size_of_all(&at) >> 20));
                        state.kept.insert(running.part, Kept { before: Before { version: running.from, instead_of: running.to }, at });
                    }
                    None => {
                        state.kept.remove(&running.part);
                    }
                }
            }
            Err(why) => {
                log(&format!("{}: {why}", running.part));
                state.failed.insert(running.part, why);
            }
        }
        self.save(&state);
        let _ = fs::remove_dir_all(run.folder());
    }

    #[cfg(test)]
    fn wait(&self) {
        if let Some(worker) = lock(&self.worker).take() {
            worker.join().unwrap();
        }
    }
}

enum Work {
    Update(Offer),
    Back(PathBuf),
}

fn perform(run: &Run, part: &dyn Updatable, work: &Work) {
    let awake = run.system.keep_awake();
    let done = match work {
        Work::Update(offer) => update(run, part, offer),
        Work::Back(kept) => part.back(run, kept),
    };
    match done {
        Ok(Done::Later) => {}
        Ok(Done::Finished(kept)) => run.updates.end(run, Ok(kept)),
        Err(why) => run.updates.end(run, Err(why)),
    }
    drop(awake);
}

fn update(run: &Run, part: &dyn Updatable, offer: &Offer) -> Result<Done, String> {
    if let Some(done) = part.again(run, offer) {
        return done;
    }
    let folder = run.folder();
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).map_err(|e| format!("The download has no room: {e}."))?;
    if run.system.free_space(&folder).is_some_and(|free| free < offer.size.saturating_add(SPARE)) {
        return Err("There is not enough free space on the PC.".into());
    }
    let download = folder.join("download");
    fetch(run, offer, &download)?;
    run.unplayed()?;
    part.put(run, offer, &download)
}

/// Takes the file off the maker's host, no more of it than the list says, and holds it against the list's sum.
fn fetch(run: &Run, offer: &Offer, to: &Path) -> Result<(), String> {
    let broke = |e: std::io::Error| format!("The download broke off: {e}.");
    let mut from = run.system.open(&offer.url)?;
    let mut file = File::create(to).map_err(broke)?;
    let mut sum = Context::new(&SHA256);
    let mut got = 0u64;
    let mut piece = vec![0; 256 << 10];
    loop {
        let length = from.read(&mut piece).map_err(broke)?;
        if length == 0 {
            break;
        }
        got += length as u64;
        if got > offer.size {
            return Err("The download is larger than its maker says.".into());
        }
        sum.update(&piece[..length]);
        file.write_all(&piece[..length]).map_err(broke)?;
        run.step("Downloading", Some((got * 100 / offer.size) as u8));
    }
    if got != offer.size {
        return Err("The download broke off.".into());
    }
    let sum: String = sum.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if !sum.eq_ignore_ascii_case(&offer.sha256) {
        return Err("The download is not the file its maker published.".into());
    }
    file.sync_all().map_err(broke)
}

/// A file, or everything in a folder, in bytes.
pub(super) fn size_of_all(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => fs::read_dir(path).map_or(0, |entries| entries.filter_map(Result::ok).map(|e| size_of_all(&e.path())).sum()),
        Ok(found) => found.len(),
        Err(_) => 0,
    }
}

/// A small list of a maker's.
fn json(system: &dyn System, url: &str) -> Result<Value, String> {
    let mut body = Vec::new();
    let cannot = |why: &str| format!("The maker's list cannot be read: {why}.");
    system.open(url)?.take(1 << 20).read_to_end(&mut body).map_err(|e| cannot(&e.to_string()))?;
    serde_json::from_slice(&body).map_err(|_| cannot("it is not one"))
}

/// A release's tag and its version. Both go into addresses and file names, so nothing else passes.
fn tag(list: &Value) -> Result<(&str, &str), String> {
    list.as_str()
        .and_then(|tag| versions::clean(tag).filter(|_| tag.trim() == tag).map(|version| (tag, version)))
        .ok_or_else(|| "The maker's list names no version.".into())
}

/// A size and a SHA-256 as a list states them.
fn stated(size: &Value, sha256: Option<&str>) -> Result<(u64, String), String> {
    let size = size.as_u64().filter(|&s| s > 0);
    let sha256 = sha256.filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    match (size, sha256) {
        (Some(size), Some(sha256)) => Ok((size, sha256.to_string())),
        _ => Err("The maker's list does not say how to check the download.".into()),
    }
}
