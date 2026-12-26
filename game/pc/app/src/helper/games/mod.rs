//! What the PC keeps on its drives and what is done about Steam's games there. Steam does the work itself: with
//! Steam closed, the game's manifest is written so that Steam, started again, sees an update it began, or the game
//! is taken off the drive; checking is Steam's own `steam://validate`. Nothing here needs a click on the PC.
//!
//! One thread carries out what was asked, a round a second, with the PC kept awake while there is something to do.
//! What Steam is at stands in its log, so a restart of this program loses only what had not been handed over.

mod appinfo;
pub mod steam;
mod vdf;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::{Client, Player, System, punktfunk, update};
use crate::shelf::{Action, Drive, Job, Kept, Newer, Shelf};
use crate::store::log;
use crate::types::Millis;
use steam::{Step, Told};

/// Steam at nothing for this long will not get on with it.
const STALLED: Millis = 15 * 60_000;
/// Steam's program has read, written and sent this much more when it was at something. It is never quite still.
const MOVES: u64 = 64 << 20;
/// Steam is given this long to close.
const CLOSING: Millis = 90_000;
/// A Steam that is not there is started again this long after the last time.
const AGAIN: Millis = 2 * 60_000;
/// Updates hold the PC awake this long at most.
const AWAKE_FOR: Millis = 60 * 60_000;
/// A game Steam has taken off its list is given up after this long.
const LOST: Millis = 60_000;
/// Punktfunk's list of games is made anew at most once a minute. What it has not taken up after this long is not waited for.
const LISTED: Millis = 90_000;
/// After a game ends, this long passes before Steam is touched: another may be started.
const AFTER_PLAY: Millis = 60_000;
const SIZE_KEPT: Duration = Duration::from_secs(600);
/// No game is put on a drive with less than this free.
const ROOM: u64 = 1 << 30;

const PLAYING: &str = "Not while somebody plays.";
const ELSEWHERE: &str = "Steam is open in another account on the PC.";
const NO_STEAM: &str = "Steam is not on this PC.";

struct Work {
    app: u32,
    action: Action,
    library: PathBuf,
    title: String,
    /// Steam has been told, or has begun it on its own.
    sent: Option<Millis>,
    stopping: bool,
    /// Where Steam's log begins to say something of this, and what it said last.
    log: u64,
    told: Told,
    /// When Steam began to fetch, what its program had written by then, and what since.
    began: Option<(Millis, u64)>,
    written: u64,
    /// Since when nothing moved, and where things stood then.
    quiet: Millis,
    mark: (u32, Step, u64),
    /// Given up then, so that the PC can sleep.
    until: Option<Millis>,
    /// Since when Steam is through with it. The job goes on until the list has the game, or no longer has it: ended sooner, the TV would
    /// read the list as it was before.
    through: Option<Millis>,
}

impl Work {
    fn new(app: u32, action: Action, library: &Path, title: String, now: Millis) -> Work {
        let until = (action == Action::Update).then_some(now + AWAKE_FOR);
        let mark = (0, Step::Waiting, 0);
        Work { app, action, library: library.into(), title, sent: None, stopping: false, log: 0, told: Told::default(), began: None, written: 0, quiet: now, mark, until, through: None }
    }

    /// Whether Steam has to be closed before this can be handed over.
    fn needs_closing(&self, steam: &Path) -> bool {
        if self.through.is_some() {
            return false;
        }
        if self.stopping {
            return true;
        }
        if self.sent.is_some() {
            return false;
        }
        match self.action {
            Action::Remove => true,
            // One that is under way is left at it. One that is paused, or waits for an hour set in Steam, is not.
            Action::Install | Action::Update => !steam::manifest(&self.library, self.app).is_some_and(|m| m.under_way() && at_it(&steam::told(steam, self.app, steam::since(steam, self.app)))),
            _ => false,
        }
    }
}

#[derive(Default)]
struct State {
    queue: Vec<Work>,
    /// Why a game's last job came to nothing, with its title.
    failed: BTreeMap<u32, (String, String)>,
    /// The thread runs.
    running: bool,
    /// When Steam was asked to close.
    closing: Option<Millis>,
    /// Steam was closed for a change and is to be there again.
    reopen: bool,
    opened: Option<Millis>,
    sizes: BTreeMap<PathBuf, (Instant, u64)>,
}

impl State {
    fn fail(&mut self, app: u32, why: &str) {
        if let Some(at) = self.queue.iter().position(|w| w.app == app) {
            let work = self.queue.remove(at);
            log(&format!("steam {app}: {:?}: {why}", work.action));
            self.failed.insert(app, (work.title, why.into()));
        }
    }
}

/// What the look at the games after play remembers.
#[derive(Default)]
pub struct AfterPlay {
    was: bool,
    ended: Option<Millis>,
}

#[derive(Default)]
pub struct Games {
    state: Mutex<State>,
    /// How many games have come or gone by jobs of ours.
    moves: AtomicU64,
}

fn app_of(id: &str) -> Option<u32> {
    id.strip_prefix("steam:")?.parse().ok().filter(|&app| app > 0)
}

fn played(system: &dyn System) -> bool {
    update::played(system)
}

/// Why Steam cannot be told anything at the moment.
fn why_not(system: &dyn System) -> Option<String> {
    if played(system) {
        Some(PLAYING.into())
    } else if system.steam_client() == Client::Elsewhere {
        Some(ELSEWHERE.into())
    } else {
        system.player().err()
    }
}

/// The drive a new game goes to: the named one, or the one with the most room.
fn choose<'a>(system: &dyn System, libraries: &'a [PathBuf], drive: Option<&str>) -> Result<&'a Path, String> {
    let (volume, library) = libraries
        .iter()
        .filter_map(|library| Some((system.volume(library)?, library)))
        .filter(|(volume, _)| drive.is_none_or(|wanted| volume.id.eq_ignore_ascii_case(wanted)))
        .max_by_key(|(volume, _)| volume.free)
        .ok_or("Games cannot be put on that drive.")?;
    if volume.free < ROOM {
        return Err("That drive is full.".into());
    }
    Ok(library)
}

fn start_steam(player: &dyn Player, steam: &Path, args: &[&str]) -> Result<(), String> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    player.start(&steam.join("steam.exe"), &args).map_err(|e| format!("Steam could not be started: {e}."))
}

/// Carries one change out on the files, with Steam closed.
fn apply(player: &dyn Player, steam: &Path, library: &Path, app: u32, action: Action, stopping: bool) -> Result<(), String> {
    let mut work = || match (action, stopping) {
        // Stopping an install takes away what there is of it.
        (Action::Remove, false) | (Action::Install, true) => match steam::manifest(library, app) {
            Some(_) => steam::remove(library, app),
            None => Ok(()),
        },
        (Action::Update, true) => steam::flag(library, app, steam::NEEDS_UPDATE | steam::INSTALLED),
        (Action::Update, false) => {
            let flags = steam::manifest(library, app).map_or(0, |m| m.flags & steam::INSTALLED);
            steam::flag(library, app, flags | steam::NEEDS_UPDATE | steam::STARTED)
        }
        (Action::Install, false) => steam::ask_for(steam, library, app),
        _ => Ok(()),
    };
    player.act(&mut work).map_err(|e| format!("The game's files could not be changed: {e}."))
}

/// Steam works on the game at this moment.
fn at_it(told: &Told) -> bool {
    told.over.is_none() && matches!(told.step, Step::Checking | Step::Fetching | Step::Storing)
}

/// How far Steam is with a game.
fn job_of(action: Action, told: &Told, work: Option<&Work>, now: Millis) -> Job {
    let step = match work {
        Some(w) if w.stopping => "Stopping",
        Some(w) if w.through.is_some() => "Finishing",
        _ if action == Action::Remove => "Removing",
        Some(w) if w.sent.is_none() => "Waiting",
        _ => match told.step {
            Step::Waiting => "Waiting",
            Step::Checking => "Checking",
            Step::Fetching => "Downloading",
            Step::Storing => "Putting it in",
            Step::Paused => "Paused",
        },
    };
    // Steam says how much there is, and its program's counter how much of that is on the drive.
    let far = told.sizes.zip(work.and_then(|w| Some((w.began?.0, w.written)))).filter(|_| matches!(told.step, Step::Fetching | Step::Storing)).map(|(s, (began, written))| {
        let stored = (s.stored + written).min(s.to_store);
        let of = |all: u64| (u128::from(all) * u128::from(stored) / u128::from(s.to_store)) as u64;
        let time = now.saturating_sub(began);
        let left = (time >= 5000 && written > 0).then(|| (u128::from(s.to_store - stored) * u128::from(time) / u128::from(written) / 1000) as u32);
        (of(100) as u8, of(s.to_fetch), s.to_fetch, left)
    });
    Job { action, step: step.into(), percent: far.map(|f| f.0), done: far.map(|f| f.1), all: far.map(|f| f.2), left: far.and_then(|f| f.3) }
}

impl Games {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes on what was asked for a game, or says why not.
    pub fn tend(&self, system: &dyn System, id: &str, action: Action, drive: Option<&str>, by: &str) -> Result<(), String> {
        let app = app_of(id).ok_or("That game cannot be changed from here.")?;
        let steam = system.steam().ok_or(NO_STEAM)?;
        if action == Action::Stop {
            let playing = played(system);
            let mut state = self.lock();
            let at = state.queue.iter().position(|w| w.app == app).ok_or("Nothing runs on that game.")?;
            if state.queue[at].through.is_some() {
                return Err("That is done already.".into());
            } else if state.queue[at].sent.is_none() {
                state.queue.remove(at);
            } else if playing {
                return Err(PLAYING.into());
            } else {
                state.queue[at].stopping = true;
            }
            log(&format!("steam {app}: stopped by {by}"));
            return Ok(());
        }
        if let Some(why) = why_not(system) {
            return Err(why);
        }
        let libraries = steam::libraries(&steam);
        let found = libraries.iter().find_map(|library| Some((library.as_path(), steam::manifest(library, app)?)));
        let installed = found.as_ref().filter(|(_, m)| m.installed());
        let (library, title) = match action {
            Action::Install if installed.is_some() => return Err("That game is on the PC already.".into()),
            Action::Install => match &found {
                Some((library, m)) => (*library, m.name.clone()),
                None => (choose(system, &libraries, drive)?, appinfo::lookup(&steam, app).and_then(|(name, _)| name).unwrap_or_default()),
            },
            Action::Update => match installed.filter(|(_, m)| m.needs_update()) {
                Some((library, m)) => (*library, m.name.clone()),
                None => return Err("There is nothing to update.".into()),
            },
            Action::Check => match installed {
                Some((library, m)) => (*library, m.name.clone()),
                None => return Err("That game is not on the PC.".into()),
            },
            Action::Remove => match &found {
                Some((_, m)) if m.flags & steam::PLAYED != 0 => return Err("That game runs at this moment.".into()),
                Some((library, m)) => (*library, m.name.clone()),
                None => return Err("That game is not on the PC.".into()),
            },
            Action::Undo => return Err("Steam keeps no version before, so this cannot be undone.".into()),
            Action::Stop => return Err("Nothing runs on that game.".into()),
        };
        let mut state = self.lock();
        if state.queue.iter().any(|w| w.app == app) {
            return Err("Something runs on that game already.".into());
        }
        log(&format!("steam {app}: {action:?} asked by {by}"));
        state.failed.remove(&app);
        state.queue.push(Work::new(app, action, library, title, system.now()));
        Ok(())
    }

    /// Starts the thread that carries out what was asked, if it does not run.
    pub fn run(self: &Arc<Self>, system: Arc<dyn System>) {
        {
            let mut state = self.lock();
            if state.running || state.queue.is_empty() {
                return;
            }
            state.running = true;
        }
        let games = self.clone();
        std::thread::spawn(move || {
            let _awake = system.keep_awake();
            while games.step(&*system) {
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }

    /// One round of the work; `false` when none is left.
    pub fn step(&self, system: &dyn System) -> bool {
        let now = system.now();
        let playing = played(system);
        let Some(steam) = system.steam() else {
            let mut state = self.lock();
            while let Some(app) = state.queue.first().map(|w| w.app) {
                state.fail(app, NO_STEAM);
            }
            state.running = false;
            return false;
        };
        let due: Vec<(u32, Action, PathBuf, bool)> = {
            let mut state = self.lock();
            state.queue.retain(|w| w.until.is_none_or(|until| now < until));
            if playing {
                // Steam holds its downloads back while a game runs, and is left alone.
                state.queue.retain(|w| w.through.is_none());
                for work in &mut state.queue {
                    work.quiet = now;
                    work.until = work.until.map(|_| now + AWAKE_FOR);
                }
                state.running = !state.queue.is_empty();
                return state.running;
            }
            state.queue.iter().filter(|w| w.needs_closing(&steam)).map(|w| (w.app, w.action, w.library.clone(), w.stopping)).collect()
        };

        let client = system.steam_client();
        let player = system.player();
        // Outside the lock: a removal takes its time, and the shelf is read meanwhile.
        let mut closed_for = Vec::new();
        let mut failed = Vec::new();
        let mut waiting = false;
        let mut ask_to_close = false;
        if !due.is_empty() {
            match (&player, client) {
                (Err(why), _) => failed.extend(due.iter().map(|d| (d.0, why.clone()))),
                (_, Client::Elsewhere) => failed.extend(due.iter().map(|d| (d.0, ELSEWHERE.to_string()))),
                (Ok(player), Client::Open) => {
                    waiting = true;
                    match self.lock().closing {
                        None => match start_steam(&**player, &steam, &["-shutdown"]) {
                            Ok(()) => ask_to_close = true,
                            Err(why) => failed.extend(due.iter().map(|d| (d.0, why.clone()))),
                        },
                        Some(since) if now.saturating_sub(since) > CLOSING => failed.extend(due.iter().map(|d| (d.0, "Steam did not close.".to_string()))),
                        Some(_) => {}
                    }
                }
                (Ok(player), Client::Closed) => {
                    for (app, action, library, stopping) in &due {
                        match apply(&**player, &steam, library, *app, *action, *stopping) {
                            Ok(()) => closed_for.push((*app, *stopping)),
                            Err(why) => failed.push((*app, why)),
                        }
                    }
                }
            }
        }

        let mut state = self.lock();
        for (app, why) in &failed {
            state.fail(*app, why);
        }
        if ask_to_close {
            state.closing = Some(now);
        }
        if !waiting && state.closing.take().is_some() {
            state.reopen = true;
        }
        for (app, stopped) in closed_for {
            if stopped {
                state.queue.retain(|w| w.app != app);
            } else if let Some(work) = state.queue.iter_mut().find(|w| w.app == app) {
                (work.sent, work.quiet, work.log) = (Some(now), now, steam::since(&steam, app));
                work.through = (work.action == Action::Remove).then_some(now);
            }
        }

        if !waiting && client != Client::Elsewhere {
            self.hand_over(&mut state, &player, &steam, client, now);
            self.follow(&mut state, &steam, system.steam_moved(), now);
        }
        state.reopen &= !state.queue.is_empty();
        let through = state.queue.iter().any(|w| w.through.is_some());
        drop(state);
        if through {
            self.settle(system, now);
        }
        let mut state = self.lock();
        state.running = !state.queue.is_empty() || state.closing.is_some();
        state.running
    }

    /// Ends what the list of games shows as it is now.
    fn settle(&self, system: &dyn System, now: Millis) {
        let listed = punktfunk::library(system).map(|titles| titles.iter().filter_map(|t| app_of(&t.id)).collect::<BTreeSet<_>>());
        let mut state = self.lock();
        state.queue.retain(|work| {
            let Some(since) = work.through else { return true };
            let before = |listed: &BTreeSet<u32>| listed.contains(&work.app) == (work.action == Action::Remove);
            let waits = now.saturating_sub(since) < LISTED && listed.as_ref().is_ok_and(before);
            if !waits {
                log(&format!("steam {}: done", work.app));
                self.moves.fetch_add(1, Ordering::Relaxed);
            }
            waits
        });
    }

    /// Another number each time a game came or went by a job: a list of games from before is out of date then. The lock has whoever finds
    /// the job gone find the new number too.
    pub fn moves(&self) -> u64 {
        let _state = self.lock();
        self.moves.load(Ordering::Relaxed)
    }

    /// Asks Steam for the checks, and sees that it is there for what it has to do.
    fn hand_over(&self, state: &mut State, player: &Result<Box<dyn Player>, String>, steam: &Path, client: Client, now: Millis) {
        let Ok(player) = player else { return };
        let mut client = client;
        let mut failed = Vec::new();
        for work in state.queue.iter_mut().filter(|w| w.sent.is_none() && !w.needs_closing(steam)) {
            work.log = steam::since(steam, work.app);
            let url = format!("steam://validate/{}", work.app);
            let asked = if work.action != Action::Check {
                Ok(())
            } else if client == Client::Open {
                start_steam(&**player, steam, &[&url])
            } else {
                (client, state.opened) = (Client::Open, Some(now));
                start_steam(&**player, steam, &["-silent", &url])
            };
            match asked {
                Ok(()) => (work.sent, work.quiet) = (Some(now), now),
                Err(why) => failed.push((work.app, why)),
            }
        }
        let wanted = state.reopen || state.queue.iter().any(|w| w.sent.is_some() && w.through.is_none());
        if wanted && client == Client::Closed && state.opened.is_none_or(|at| now.saturating_sub(at) >= AGAIN || state.reopen) {
            state.opened = Some(now);
            if let Err(why) = start_steam(&**player, steam, &["-silent"]) {
                log(&why);
            }
        }
        state.reopen = false;
        for (app, why) in failed {
            state.fail(app, &why);
        }
    }

    /// Reads how far Steam is, and ends what is done or will not be. `written` is what its program has put on the drives since it was started, and
    /// `all` what it has moved altogether.
    fn follow(&self, state: &mut State, steam: &Path, (written, all): (u64, u64), now: Millis) {
        let mut done = Vec::new();
        let mut failed = Vec::new();
        let mut moved = false;
        for work in state.queue.iter_mut().filter(|w| !w.stopping && w.sent.is_some() && w.through.is_none()) {
            let Some(found) = steam::manifest(&work.library, work.app) else {
                if now.saturating_sub(work.quiet) > LOST {
                    failed.push((work.app, "Steam took the game off its list.".to_string()));
                }
                continue;
            };
            work.told = steam::told(steam, work.app, work.log);
            let over = match (&work.told.over, work.action) {
                (Some(Err(why)), _) => {
                    failed.push((work.app, format!("Steam gave up: {why}.")));
                    continue;
                }
                (Some(Ok(())), Action::Check) => true,
                (_, Action::Check) => false,
                _ => found.installed() && !found.pending(),
            };
            if over {
                if work.action == Action::Install { work.through = Some(now) } else { done.push(work.app) }
                continue;
            }
            if matches!(work.told.step, Step::Fetching | Step::Storing) {
                // Another Steam counts from nothing.
                if work.began.is_none_or(|(_, had)| written < had) {
                    work.began = Some((now, written));
                }
                work.written = written - work.began.map_or(written, |(_, had)| had);
            }
            if (found.flags, work.told.step) != (work.mark.0, work.mark.1) || all.abs_diff(work.mark.2) >= MOVES {
                (work.mark, work.quiet, moved) = ((found.flags, work.told.step, all), now, true);
            }
            if now.saturating_sub(work.quiet) > STALLED {
                failed.push((work.app, "Steam did not get on with it. Look at Steam on the PC.".into()));
            }
        }
        // While one moves, the others wait for their turn.
        if moved {
            state.queue.iter_mut().for_each(|w| w.quiet = now);
        }
        for app in done {
            log(&format!("steam {app}: done"));
            state.queue.retain(|w| w.app != app);
        }
        for (app, why) in failed {
            state.fail(app, &why);
        }
    }

    /// Looked at every while: after a game ends, Steam is let finish what is due, since the PC sleeps soon and the
    /// next start would wait for it. `true` when there is work now.
    pub fn after_play(&self, system: &dyn System, seen: &mut AfterPlay) -> bool {
        let now = system.now();
        if played(system) {
            *seen = AfterPlay { was: true, ended: None };
            return false;
        }
        if std::mem::take(&mut seen.was) {
            seen.ended = Some(now);
        }
        if seen.ended.is_none_or(|at| now.saturating_sub(at) < AFTER_PLAY) {
            return false;
        }
        seen.ended = None;
        if why_not(system).is_some() {
            return false;
        }
        let Some(steam) = system.steam() else { return false };
        let libraries = steam::libraries(&steam);
        let mut state = self.lock();
        for (library, m) in steam::manifests(&libraries) {
            // One paused at the PC, or to be updated only when started, was left so on purpose.
            if m.needs_update() && !m.at_launch_only && m.flags & (steam::PAUSED | steam::PLAYED) == 0 && !state.queue.iter().any(|w| w.app == m.app) {
                log(&format!("steam {}: updated after play", m.app));
                state.queue.push(Work::new(m.app, Action::Update, library, m.name, now));
            }
        }
        !state.queue.is_empty()
    }

    /// The size of a folder of the owner's own, walked at most every ten minutes.
    fn size_of(&self, folder: &Path) -> u64 {
        if let Some((at, size)) = self.lock().sizes.get(folder)
            && at.elapsed() < SIZE_KEPT
        {
            return *size;
        }
        let size = update::size_of_all(folder);
        self.lock().sizes.insert(folder.into(), (Instant::now(), size));
        size
    }

    /// The games of the PC's library with what Steam says of them, and those Steam is at.
    pub fn shelf(&self, system: &dyn System, entries: &[punktfunk::Entry]) -> Shelf {
        let steam = system.steam();
        let libraries = steam.as_deref().map(steam::libraries).unwrap_or_default();
        let manifests = steam::manifests(&libraries);
        let mut drives: BTreeMap<String, Drive> = BTreeMap::new();
        for volume in libraries.iter().filter_map(|l| system.volume(l)) {
            drives.entry(volume.id.clone()).or_insert(Drive { takes: true, ..volume });
        }
        let mut own = Vec::new();
        for entry in entries.iter().filter(|e| app_of(&e.id).is_none()) {
            let volume = entry.program.as_deref().and_then(|p| system.volume(p));
            // Only Longshot's folder is known to be the game's and nothing else's.
            let bytes = entry.launcher.as_deref().map(|folder| self.size_of(folder));
            let drive = volume.as_ref().map(|v| v.id.clone());
            own.push(Kept { id: entry.id.clone(), title: entry.title.clone(), drive, bytes, ..Kept::default() });
            if let Some(volume) = volume {
                drives.entry(volume.id.clone()).or_insert(volume);
            }
        }

        let busy = why_not(system);
        let client = system.steam_client();
        let now = system.now();
        let state = self.lock();
        let mut listed = BTreeSet::new();
        let mut kept = |app: u32, title: Option<&str>| {
            if !listed.insert(app) {
                return None;
            }
            let found = manifests.iter().find(|(_, m)| m.app == app);
            let manifest = found.map(|(_, m)| m);
            let work = state.queue.iter().find(|w| w.app == app);
            let failed = state.failed.get(&app);
            // What Steam does on its own, asked at the PC or begun before this program started.
            let own = manifest.zip(steam.as_deref()).filter(|(m, _)| client == Client::Open && m.under_way());
            let own = own.map(|(m, steam)| (m, steam::told(steam, app, steam::since(steam, app)))).filter(|(_, told)| at_it(told));
            let job = match work {
                Some(work) => Some(job_of(work.action, &work.told, Some(work), now)),
                None => own.map(|(m, told)| job_of(if m.installed() { Action::Update } else { Action::Install }, &told, None, now)),
            };
            let name = title.map(str::to_string).or_else(|| manifest.map(|m| m.name.clone()).filter(|n| !n.is_empty()));
            let name = name.or_else(|| work.map(|w| w.title.clone())).or_else(|| failed.map(|f| f.0.clone())).unwrap_or_default();
            let newer = manifest
                .filter(|m| job.is_none() && m.needs_update())
                .map(|m| Newer { version: None, bytes: Some(m.to_fetch.saturating_sub(m.fetched)).filter(|&b| b > 0) });
            let can = match (work, &job, manifest) {
                (Some(w), _, _) if w.stopping || w.through.is_some() => Vec::new(),
                (Some(_), _, _) => vec![Action::Stop],
                (None, Some(_), _) => Vec::new(),
                (None, None, Some(m)) if m.flags & steam::PLAYED != 0 => Vec::new(),
                (None, None, Some(m)) if m.installed() => {
                    let update = m.needs_update().then_some(Action::Update);
                    update.into_iter().chain([Action::Check, Action::Remove]).collect()
                }
                (None, None, Some(_)) => vec![Action::Install, Action::Remove],
                (None, None, None) => vec![Action::Install],
            };
            Some(Kept {
                id: format!("steam:{app}"),
                title: name,
                drive: found.map(|(l, _)| *l).or(work.map(|w| w.library.as_path())).and_then(|l| system.volume(l)).map(|v| v.id),
                bytes: manifest.map(|m| m.size).filter(|&b| b > 0),
                version: None,
                changed: manifest.map(|m| m.updated).filter(|&at| at > 0),
                newer,
                before: None,
                can,
                job,
                failed: failed.map(|f| f.1.clone()),
            })
        };
        let mut games = own;
        // The library's games first; then what is not in it yet or no more: on its way, half there, or failed.
        for entry in entries {
            if let Some(app) = app_of(&entry.id)
                && manifests.iter().any(|(_, m)| m.app == app)
            {
                games.extend(kept(app, Some(&entry.title)));
            }
        }
        let unfinished = manifests.iter().filter(|(_, m)| !m.installed() || m.pending()).map(|(_, m)| m.app);
        for app in unfinished.chain(state.queue.iter().map(|w| w.app)).chain(state.failed.keys().copied()) {
            games.extend(kept(app, None));
        }
        Shelf { drives: drives.into_values().collect(), games, fetches: !libraries.is_empty(), busy }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;
    use std::sync::atomic::Ordering::SeqCst;

    use super::*;
    use crate::helper::tests::TestSystem;

    const PORTAL: u32 = 400;
    const OVER: &str = "scheduler finished : removed from schedule (result No Error, state 0xc) ";

    /// A PC with Steam in `C` and a second library in `D`, which has more room.
    struct Pc {
        system: TestSystem,
        games: Games,
    }

    fn pc() -> Pc {
        let system = TestSystem::new();
        let (steam, other) = (system.dir.path().join("C").join("Steam"), system.dir.path().join("D").join("Library"));
        for library in [&steam, &other] {
            fs::create_dir_all(library.join("steamapps").join("common")).unwrap();
        }
        let listed = format!("\"libraryfolders\" {{ \"1\" {{ \"path\" \"{}\" }} }}", other.to_string_lossy().replace('\\', "\\\\"));
        fs::write(steam.join("steamapps").join("libraryfolders.vdf"), listed).unwrap();
        fs::create_dir_all(steam.join("appcache")).unwrap();
        fs::write(steam.join("appcache").join("appinfo.vdf"), appinfo::tests::made_up(&[(620, "Portal 2", "Portal 2")])).unwrap();
        *system.stage.steam.lock().unwrap() = Some(steam);
        Pc { system, games: Games::default() }
    }

    impl Pc {
        fn library(&self, drive: &str) -> PathBuf {
            self.system.dir.path().join(drive).join(if drive == "C" { "Steam" } else { "Library" })
        }

        /// The manifest of a game as Steam would have it.
        fn says(&self, drive: &str, app: u32, more: &str) {
            let apps = self.library(drive).join("steamapps");
            fs::create_dir_all(apps.join("common").join(app.to_string())).unwrap();
            let text = format!("\"AppState\" {{ \"appid\" \"{app}\" \"name\" \"Portal\" \"installdir\" \"{app}\" {more} }}");
            fs::write(apps.join(format!("appmanifest_{app}.acf")), text).unwrap();
        }

        /// What Steam writes into its log of a game.
        fn logs(&self, app: u32, lines: &[&str]) {
            let folder = self.library("C").join("logs");
            fs::create_dir_all(&folder).unwrap();
            let mut log = fs::OpenOptions::new().create(true).append(true).open(folder.join("content_log.txt")).unwrap();
            for line in lines {
                write!(log, "[2026-12-24 19:29:42] AppID {app} {line}\r\n").unwrap();
            }
        }

        fn writes(&self, bytes: u64) {
            self.system.stage.written.fetch_add(bytes, SeqCst);
        }

        fn flags(&self, drive: &str, app: u32) -> Option<u32> {
            steam::manifest(&self.library(drive), app).map(|m| m.flags)
        }

        fn ask(&self, app: u32, action: Action) -> Result<(), String> {
            self.games.tend(&self.system, &format!("steam:{app}"), action, None, "TV")
        }

        fn step(&self) -> bool {
            self.system.stage.later.fetch_add(1000, SeqCst);
            self.games.step(&self.system)
        }

        fn wait(&self, ms: u64) {
            self.system.stage.later.fetch_add(ms, SeqCst);
        }

        fn shelf(&self) -> Shelf {
            let entry = punktfunk::Entry { id: format!("steam:{PORTAL}"), title: "Portal".into(), program: None, launcher: None };
            self.games.shelf(&self.system, &[entry])
        }

        fn game(&self, app: u32) -> Kept {
            self.shelf().games.into_iter().find(|g| g.id == format!("steam:{app}")).unwrap()
        }

        fn started(&self) -> Vec<String> {
            std::mem::take(&mut *self.system.stage.started.lock().unwrap())
        }

        fn client(&self, client: Client) {
            *self.system.stage.client.lock().unwrap() = client;
        }
    }

    #[test]
    fn an_update_closes_steam_marks_the_game_starts_it_again_and_shows_how_far_it_is() {
        let pc = pc();
        pc.says("D", PORTAL, r#""StateFlags" "6" "SizeOnDisk" "4096" "BytesToDownload" "1000" "BytesDownloaded" "0""#);
        pc.client(Client::Open);
        let listed = pc.game(PORTAL);
        assert_eq!((listed.can.as_slice(), listed.newer.and_then(|n| n.bytes), listed.drive.as_deref()), (&[Action::Update, Action::Check, Action::Remove][..], Some(1000), Some("D")));
        pc.ask(PORTAL, Action::Update).unwrap();
        assert_eq!(pc.game(PORTAL).job.unwrap().step, "Waiting");
        assert_eq!(pc.ask(PORTAL, Action::Remove), Err("Something runs on that game already.".into()));

        assert!(pc.step());
        assert_eq!(pc.started(), ["-shutdown"]);
        assert_eq!(pc.flags("D", PORTAL), Some(6), "not while Steam is there");
        assert!(pc.step());
        assert_eq!((pc.started(), pc.flags("D", PORTAL)), (vec!["-silent".to_string()], Some(1030)));

        // The manifest stands still from here on until it is over.
        pc.client(Client::Open);
        pc.writes(300);
        pc.logs(PORTAL, &["App update changed : Running Update,Reconfiguring,", "update started : download 0/1000, store 0/0, reuse 0/50, delta 0/7, stage 0/2000 "]);
        pc.step();
        assert_eq!(pc.game(PORTAL).job.unwrap().step, "Waiting");
        pc.logs(PORTAL, &["App update changed : Running Update,Downloading,Staging,"]);
        pc.step();
        pc.wait(9000);
        pc.writes(1100);
        pc.step();
        let job = pc.game(PORTAL).job.unwrap();
        assert_eq!((job.step.as_str(), job.percent, job.done, job.all, job.left), ("Downloading", Some(55), Some(550), Some(1000), Some(8)));
        assert_eq!(pc.game(PORTAL).can, [Action::Stop]);
        pc.logs(PORTAL, &["App update changed : Running Update,Committing,"]);
        pc.writes(900);
        assert!(pc.step());
        let job = pc.game(PORTAL).job.unwrap();
        assert_eq!((job.step.as_str(), job.percent), ("Putting it in", Some(100)));

        pc.says("D", PORTAL, r#""StateFlags" "4""#);
        pc.logs(PORTAL, &[OVER]);
        assert!(!pc.step(), "done, so the PC may sleep");
        let done = pc.game(PORTAL);
        assert_eq!((done.job, done.failed, done.newer), (None, None, None));
    }

    #[test]
    fn a_game_that_is_not_here_goes_to_the_drive_with_room_under_its_own_name() {
        let pc = pc();
        pc.ask(620, Action::Install).unwrap();
        let game = pc.game(620);
        assert_eq!((game.title.as_str(), game.drive.as_deref(), game.job.map(|j| j.action)), ("Portal 2", Some("D"), Some(Action::Install)));
        pc.step();
        let manifest = steam::manifest(&pc.library("D"), 620).unwrap();
        assert_eq!((manifest.flags, manifest.folder.as_str(), manifest.name.as_str()), (1026, "Portal 2", "Portal 2"));
        assert_eq!(pc.started(), ["-silent"], "Steam was closed");
        // Named, the drive is taken.
        pc.games.tend(&pc.system, "steam:7", Action::Install, Some("c"), "TV").unwrap();
        pc.client(Client::Closed);
        pc.step();
        assert_eq!(steam::manifest(&pc.library("C"), 7).unwrap().folder, "app_7");
        assert_eq!(pc.games.tend(&pc.system, "steam:8", Action::Install, Some("Z"), "TV"), Err("Games cannot be put on that drive.".into()));
    }

    #[test]
    fn stop_takes_back_what_was_asked_for() {
        let pc = pc();
        // Not yet handed over: nothing was touched.
        pc.ask(620, Action::Install).unwrap();
        pc.ask(620, Action::Stop).unwrap();
        assert!(!pc.step() && pc.started().is_empty() && pc.flags("D", 620).is_none());
        // Under way: Steam is closed, and what there is goes.
        pc.ask(620, Action::Install).unwrap();
        pc.step();
        pc.client(Client::Open);
        pc.started();
        pc.ask(620, Action::Stop).unwrap();
        assert_eq!(pc.game(620).job.unwrap().step, "Stopping");
        pc.step();
        pc.client(Client::Closed);
        assert!(!pc.step());
        assert_eq!((pc.flags("D", 620), pc.started()), (None, vec!["-shutdown".to_string(), "-silent".to_string()]));
    }

    #[test]
    fn a_removal_waits_for_steam_to_close_and_takes_the_folder_and_the_manifest() {
        let pc = pc();
        pc.says("D", PORTAL, r#""StateFlags" "4""#);
        pc.client(Client::Open);
        pc.ask(PORTAL, Action::Remove).unwrap();
        pc.step();
        let folder = pc.library("D").join("steamapps").join("common").join("400");
        assert!(folder.exists());
        pc.client(Client::Closed);
        assert!(!pc.step());
        assert!(!folder.exists() && pc.flags("D", PORTAL).is_none());
        assert_eq!(pc.started(), ["-shutdown", "-silent"], "and Steam is there again");
        assert!(pc.shelf().games.is_empty());
    }

    #[test]
    fn a_game_that_came_or_went_is_told_once_the_list_of_games_has_it_so() {
        let mut pc = pc();
        fn lists(pc: &mut Pc, titles: &str) {
            pc.system.answers.insert("/api/v1/library", titles.as_bytes().to_vec());
        }
        let step = |pc: &Pc| pc.game(620).job.map(|j| j.step);
        lists(&mut pc, "[]");
        pc.ask(620, Action::Install).unwrap();
        pc.step();
        pc.client(Client::Open);
        pc.says("D", 620, r#""StateFlags" "4""#);
        assert!(pc.step());
        assert_eq!((step(&pc), pc.game(620).can), (Some("Finishing".into()), Vec::new()));
        assert!(pc.ask(620, Action::Stop).is_err(), "which would take the game away again");
        assert_eq!(pc.games.moves(), 0);
        lists(&mut pc, r#"[{"id":"steam:620","store":"steam","title":"Portal 2","art":{}}]"#);
        assert!(!pc.step());
        assert_eq!(pc.games.moves(), 1, "the helper reads the list anew");

        pc.ask(620, Action::Remove).unwrap();
        pc.step();
        pc.client(Client::Closed);
        assert!(pc.step() && pc.flags("D", 620).is_none());
        assert_eq!(step(&pc), Some("Finishing".into()));
        pc.wait(LISTED);
        assert!(!pc.step(), "it is not waited for for ever");
    }

    #[test]
    fn a_check_is_steams_own_and_over_when_steam_says_so() {
        let pc = pc();
        // Of the time before, nothing counts.
        pc.logs(PORTAL, &["App update changed : Running Update,Downloading,Staging,", OVER]);
        pc.says("D", PORTAL, r#""StateFlags" "4" "BytesToDownload" "700" "BytesDownloaded" "700""#);
        pc.client(Client::Open);
        pc.ask(PORTAL, Action::Check).unwrap();
        assert!(pc.step());
        assert_eq!(pc.started(), ["steam://validate/400"]);
        assert_eq!(pc.game(PORTAL).job.map(|j| (j.step, j.percent)), Some(("Waiting".into(), None)));
        pc.logs(PORTAL, &["App update changed : Running Update,Verifying Installed,"]);
        for _ in 0..3 {
            pc.wait(STALLED - 2000);
            pc.writes(MOVES);
            assert!(pc.step(), "it takes as long as it takes");
            assert_eq!(pc.game(PORTAL).job.unwrap().step, "Checking");
        }
        pc.logs(PORTAL, &["App update changed : None", OVER]);
        assert!(!pc.step());
        assert_eq!(pc.game(PORTAL).failed, None);

        pc.ask(PORTAL, Action::Check).unwrap();
        pc.step();
        pc.logs(PORTAL, &["scheduler finished : removed from schedule (result Disk read failure, state 0xc) "]);
        assert!(!pc.step());
        assert_eq!(pc.game(PORTAL).failed.as_deref(), Some("Steam gave up: Disk read failure."));
    }

    #[test]
    fn a_paused_update_goes_on_and_one_under_way_is_left_at_it() {
        let pc = pc();
        pc.client(Client::Open);
        pc.says("D", PORTAL, r#""StateFlags" "1542""#);
        assert_eq!(pc.game(PORTAL).job, None);
        pc.ask(PORTAL, Action::Update).unwrap();
        pc.step();
        assert_eq!(pc.started(), ["-shutdown"]);
        pc.client(Client::Closed);
        pc.step();
        assert_eq!((pc.started(), pc.flags("D", PORTAL)), (vec!["-silent".to_string()], Some(1030)));

        pc.says("D", 7, r#""StateFlags" "1030""#);
        pc.logs(7, &["App update changed : Running Update,Downloading,Staging,"]);
        pc.client(Client::Open);
        let own = pc.game(7).job.unwrap();
        assert_eq!((own.action, own.step.as_str(), own.percent), (Action::Update, "Downloading", None), "begun by Steam itself");
        pc.ask(7, Action::Update).unwrap();
        assert!(pc.step());
        assert!(pc.started().is_empty());
    }

    #[test]
    fn nothing_is_touched_while_somebody_plays_or_steam_is_elsewhere() {
        let pc = pc();
        pc.says("D", PORTAL, r#""StateFlags" "6""#);
        pc.system.stage.playing.store(true, SeqCst);
        assert_eq!(pc.ask(PORTAL, Action::Update), Err(PLAYING.into()));
        assert_eq!(pc.shelf().busy.as_deref(), Some(PLAYING));
        pc.system.stage.playing.store(false, SeqCst);
        pc.client(Client::Elsewhere);
        assert_eq!(pc.ask(PORTAL, Action::Remove), Err(ELSEWHERE.into()));
        pc.client(Client::Open);
        pc.ask(PORTAL, Action::Update).unwrap();
        // Somebody sits down before Steam was closed for it.
        pc.system.stage.playing.store(true, SeqCst);
        assert!(pc.step());
        assert!(pc.started().is_empty());
    }

    #[test]
    fn a_steam_that_does_nothing_ends_the_job_with_the_reason() {
        let pc = pc();
        pc.ask(620, Action::Install).unwrap();
        pc.step();
        pc.client(Client::Open);
        assert!(pc.step());
        pc.wait(STALLED);
        assert!(!pc.step());
        let game = pc.game(620);
        assert_eq!((game.failed.as_deref(), game.can.as_slice()), (Some("Steam did not get on with it. Look at Steam on the PC."), &[Action::Install, Action::Remove][..]));
    }

    #[test]
    fn after_a_game_what_is_due_is_updated_for_an_hour_at_most() {
        let pc = pc();
        pc.says("C", PORTAL, r#""StateFlags" "6""#);
        // Left paused at the PC, and only when started: neither is touched.
        pc.says("C", 1, r#""StateFlags" "518""#);
        pc.says("C", 2, r#""StateFlags" "6" "AutoUpdateBehavior" "1""#);
        let mut seen = AfterPlay::default();
        assert!(!pc.games.after_play(&pc.system, &mut seen), "nobody played");
        pc.system.stage.playing.store(true, SeqCst);
        pc.games.after_play(&pc.system, &mut seen);
        pc.system.stage.playing.store(false, SeqCst);
        assert!(!pc.games.after_play(&pc.system, &mut seen), "another game may follow");
        pc.wait(AFTER_PLAY);
        assert!(pc.games.after_play(&pc.system, &mut seen));
        pc.step();
        assert_eq!((pc.flags("C", PORTAL), pc.flags("C", 1), pc.flags("C", 2)), (Some(1030), Some(518), Some(6)));
        pc.client(Client::Open);
        assert!(pc.step());
        pc.wait(AWAKE_FOR);
        assert!(!pc.step());
        assert_eq!(pc.game(PORTAL).failed, None, "given up without a word: Steam has it and goes on another time");
    }
}
