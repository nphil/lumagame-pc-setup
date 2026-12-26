use std::collections::HashMap;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize};

use serde_json::json;

use super::*;
use crate::helper::tests::TestSystem;
use crate::helper::{Job, Jobs, Player};

type Look = Box<dyn Fn() + Send>;

/// What the made-up PC's updates meet, and what the tests change while they run.
#[derive(Default)]
pub struct Stage {
    pub web: Mutex<HashMap<String, Vec<u8>>>,
    pub free: Mutex<Option<u64>>,
    pub playing: AtomicBool,
    pub awake: AtomicUsize,
    pub later: AtomicU64,
    pub replaced: Mutex<Vec<PathBuf>>,
    /// Where the made-up Steam is, whether it runs, and what it was started with.
    pub steam: Mutex<Option<PathBuf>>,
    pub client: Mutex<crate::helper::Client>,
    pub started: Mutex<Vec<String>>,
    /// What its program has written to the drives.
    pub written: AtomicU64,
    /// The step that fails.
    broken: Mutex<Option<&'static str>>,
    /// The step at which somebody starts to play.
    somebody: Mutex<Option<&'static str>>,
    /// What the builder says.
    lines: Mutex<Vec<&'static str>>,
    upscalers: Mutex<Vec<&'static str>>,
    /// What the builder was last started with.
    args: Mutex<Vec<String>>,
    /// Called after each of the builder's lines.
    look: Mutex<Option<Look>>,
}

impl Stage {
    pub fn meet(&self, step: &str) -> Result<(), String> {
        if *lock(&self.somebody) == Some(step) {
            self.playing.store(true, SeqCst);
        }
        if *lock(&self.broken) == Some(step) { Err(format!("{step} broke")) } else { Ok(()) }
    }
}

impl Player for Arc<Stage> {
    fn act(&self, work: &mut dyn FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
        work()
    }

    /// As Steam does: told to shut down it is gone, started it is there.
    fn start(&self, _: &Path, args: &[String]) -> std::io::Result<()> {
        lock(&self.started).push(args.join(" "));
        *lock(&self.client) = if args == ["-shutdown"] { crate::helper::Client::Closed } else { crate::helper::Client::Open };
        Ok(())
    }

    fn run(&self, program: &Path, args: &[String], env: &[(String, String)], line: &mut dyn FnMut(&str)) -> std::io::Result<u32> {
        *lock(&self.args) = args.to_vec();
        assert_eq!(env, [("LONGSHOT_CACHE".to_string(), "/c".to_string())]);
        for said in lock(&self.lines).iter() {
            line(said);
            if let Some(look) = lock(&self.look).as_ref() {
                look();
            }
        }
        if self.meet("build").is_err() {
            return Ok(1);
        }
        build_in(program.parent().unwrap(), &lock(&self.upscalers));
        Ok(0)
    }
}

fn build_in(version: &Path, upscalers: &[&str]) {
    let built = version.join("builds/default");
    fs::create_dir_all(&built).unwrap();
    fs::write(built.join("longshot_build.json"), json!({ "upscalers": upscalers }).to_string()).unwrap();
    fs::write(built.join("longshot-game.exe"), "game").unwrap();
}

struct Pc {
    jobs: Jobs<TestSystem>,
    stage: Arc<Stage>,
    root: PathBuf,
}

fn sha(bytes: &[u8]) -> String {
    ring::digest::digest(&SHA256, bytes).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

const FRAMES: &str = "https://github.com/dashdogy/MFG-Unlocker/releases/download/v1.9.0/MFGUnlocker-v1.9.0.zip";
const LONGSHOT: &str = "https://git.magicbean.dev/MagicBeanDev/Longshot/releases/download/v4.3.1/longshot-builder-v4.3.1-windows-x64";

const PROFILE: &str = "longshot/profiles/default";
const SAVE: &str = "saves/save/me/slot_00/progress.sav";

/// A program for Windows as far as its header goes: a console one.
fn program() -> Vec<u8> {
    let mut bytes = vec![0u8; 256];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[0x3c] = 0x40;
    bytes[0x40..0x44].copy_from_slice(b"PE\0\0");
    bytes[0x40 + 24 + 68] = 3;
    bytes
}

/// A PC with frame generation 1.8.1, this program 0.1.5 and Longshot 4.3.0, and a newer release of each.
fn pc(before: impl FnOnce(&TestSystem)) -> Pc {
    let mut system = TestSystem::new();
    let (stage, root) = (system.stage.clone(), system.dir.path().to_path_buf());
    let frames = system.games_folder().join("frames");
    fs::create_dir_all(&frames).unwrap();
    fs::write(frames.join("MFGUnlocker.dll"), "version 1.8.1").unwrap();
    let old = root.join("longshot/versions/v4.3.0");
    build_in(&old, &["dlss"]);
    fs::write(old.join("Longshot.exe"), "old").unwrap();
    fs::write(old.join("version.json"), r#"{"id":"v4.3.0","version":"4.3.0"}"#).unwrap();
    let profile = root.join(PROFILE);
    fs::create_dir_all(profile.join("saves/save/me/slot_00")).unwrap();
    fs::write(profile.join(SAVE), "the forest").unwrap();
    let words = ["LONGSHOT_CACHE=/c", &old.join("Longshot.exe").to_string_lossy(), "--profile", &profile.to_string_lossy()].map(|w| json!({ "name": "args", "value": w }));
    let library = json!([{ "id": "custom:z", "store": "own", "title": "Zelda", "art": {}, "launch": { "kind": "exec", "value": "play", "args": words } }]);
    system.answers.insert("/api/v1/library", library.to_string().into_bytes());

    let (library, builder, this) = (b"version 1.9.0".to_vec(), program(), b"the next program".to_vec());
    let release = json!({ "tag_name": "v1.9.0", "assets": [{ "name": "MFGUnlocker-v1.9.0.zip", "size": library.len(), "digest": format!("sha256:{}", sha(&library)) }] });
    let manifest = json!({ "v": 1, "version": "v4.3.1", "channel": "stable", "platform": "windows-x64", "stamps": {},
        "full": { "name": "longshot-builder-v4.3.1-windows-x64.exe", "size": builder.len(), "sha256": sha(&builder) } });
    let ours = json!({ "version": "0.1.9", "size": this.len(), "sha256": sha(&this) });
    let url = format!("{}/lumapc.exe", lumagame::LIST.rsplit_once('/').unwrap().0);
    lock(&stage.web).extend([
        (frames::LIST.to_string(), release.to_string().into_bytes()),
        (FRAMES.to_string(), library),
        (longshot::LIST.to_string(), br#"{"tag_name":"v4.3.1"}"#.to_vec()),
        (format!("{LONGSHOT}.json"), manifest.to_string().into_bytes()),
        (format!("{LONGSHOT}.exe"), builder),
        (lumagame::LIST.to_string(), ours.to_string().into_bytes()),
        (url, this),
    ]);
    *lock(&stage.upscalers) = vec!["dlss"];
    before(&system);
    Pc { jobs: Jobs::new(system), stage, root }
}

impl Pc {
    fn ask(&self, part: &str, version: Option<&str>) -> Result<(), String> {
        let (part, by) = (part.to_string(), "Me".to_string());
        let job = match version {
            Some(version) => Job::Update { part, version: version.into(), by },
            None => Job::UndoUpdate { part, by },
        };
        self.jobs.work(&job).map(drop)
    }

    fn status(&self) -> Status {
        serde_json::from_value(self.jobs.work(&Job::Updates {}).unwrap()).unwrap()
    }

    /// Asks and sees the work through.
    fn run(&self, part: &str, version: Option<&str>) -> Status {
        self.ask(part, version).unwrap();
        self.jobs.updates.wait();
        self.status()
    }

    fn library(&self) -> String {
        fs::read_to_string(self.jobs.system.games_folder().join("frames/MFGUnlocker.dll")).unwrap()
    }

    fn private(&self) -> PathBuf {
        self.jobs.system.private_folder()
    }

    /// Nothing runs, nothing is half there, and the PC may sleep.
    fn idle(&self) {
        assert!(self.status().running.is_none());
        assert!(!self.private().join("update").exists());
        assert_eq!(self.stage.awake.load(SeqCst), 0);
    }
}

#[test]
fn frames_are_updated_and_the_version_before_comes_back_with_undo() {
    let pc = pc(|_| {});
    let status = pc.run("frames", Some("1.9.0"));
    pc.idle();
    assert_eq!(pc.library(), "version 1.9.0");
    let done = &status.finished[0];
    assert_eq!((done.from.as_str(), done.to.as_str(), done.by.as_str(), done.undo), ("1.8.1", "1.9.0", "Me", false));
    assert_eq!(status.kept["frames"].version, "1.8.1");
    pc.jobs.work(&Job::UpdatesSeen { upto: done.n }).unwrap();

    let status = pc.run("frames", None);
    pc.idle();
    assert_eq!(pc.library(), "version 1.8.1");
    assert!(status.kept.is_empty());
    assert!(matches!(&status.finished[..], [f] if f.undo && f.to == "1.8.1"));
    assert_eq!(pc.ask("frames", None).unwrap_err(), "There is no update to take back.");
}

#[test]
fn nothing_starts_while_somebody_plays_or_for_a_version_that_is_not_the_newest() {
    let pc = pc(|_| {});
    assert_eq!(pc.ask("frames", Some("1.8.5")).unwrap_err(), "That is not the newest version any more. Look again.");
    assert_eq!(pc.ask("punktfunk", Some("1")).unwrap_err(), "This part cannot be updated from here.");
    pc.stage.playing.store(true, SeqCst);
    assert_eq!(pc.ask("frames", Some("1.9.0")).unwrap_err(), "Not while somebody plays.");

    // Somebody starts to play while the download comes.
    pc.stage.playing.store(false, SeqCst);
    *lock(&pc.stage.somebody) = Some("download");
    let status = pc.run("frames", Some("1.9.0"));
    pc.idle();
    assert_eq!(status.failed["frames"], "Somebody started to play, so nothing was changed.");
    assert_eq!(pc.library(), "version 1.8.1");
}

#[test]
fn a_download_that_is_not_the_makers_file_is_not_used() {
    let pc = pc(|_| {});
    for (served, why) in [("version 6.6.6", "not the file"), ("version 1.9.0 and more", "larger"), ("version", "broke off")] {
        lock(&pc.stage.web).insert(FRAMES.into(), served.into());
        let status = pc.run("frames", Some("1.9.0"));
        pc.idle();
        assert!(status.failed["frames"].contains(why), "{served}: {}", status.failed["frames"]);
        assert_eq!(pc.library(), "version 1.8.1");
    }
}

#[test]
fn a_failure_in_any_step_leaves_the_one_in_use() {
    let pc = pc(|_| {});
    *lock(&pc.stage.free) = Some(1 << 20);
    assert!(pc.run("frames", Some("1.9.0")).failed["frames"].contains("free space"));
    *lock(&pc.stage.free) = None;
    *lock(&pc.stage.broken) = Some("unzip");
    assert_eq!(pc.run("frames", Some("1.9.0")).failed["frames"], "unzip broke");
    pc.idle();
    assert_eq!(pc.library(), "version 1.8.1");
    *lock(&pc.stage.broken) = Some("replace");
    let status = pc.run("lumagame", Some("0.1.9"));
    pc.idle();
    assert_eq!(status.failed["lumagame"], "replace broke");

    // A new try takes the sentence away.
    *lock(&pc.stage.broken) = None;
    assert!(!pc.run("frames", Some("1.9.0")).failed.contains_key("frames"));
}

#[test]
fn longshot_is_built_beside_the_old_one_and_undo_sets_it_aside() {
    let pc = pc(|_| {});
    let versions = pc.root.join("longshot/versions");
    let names = || {
        let mut names: Vec<String> = fs::read_dir(&versions).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    *lock(&pc.stage.lines) = vec!["progress 0.25 Reading the game", "a line of chatter", "progress 0.9 Preparing graphics"];
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (looks, updates, run) = (seen.clone(), pc.jobs.updates.clone(), pc.jobs.update_run());
    *lock(&pc.stage.look) = Some(Box::new(move || {
        let under_way = updates.status(&run).running.unwrap();
        let busy = updates.start(run.clone(), "frames", Some("1.9.0"), "Me").unwrap_err();
        assert_eq!(busy, "Another update is running.");
        lock(&looks).push((under_way.progress.step, under_way.progress.percent));
    }));

    let status = pc.run("longshot", Some("4.3.1"));
    pc.idle();
    *lock(&pc.stage.look) = None;
    assert!(status.failed.is_empty(), "{:?}", status.failed);
    assert_eq!(*lock(&seen), [25, 25, 90].map(|p| ("Building".to_string(), Some(p))));
    assert_eq!(names(), ["v4.3.0", "v4.3.1"]);
    let new = versions.join("v4.3.1");
    assert_eq!(fs::read(new.join("Longshot.exe")).unwrap()[0x40 + 24 + 68], 2, "without a window");
    let note: Value = serde_json::from_slice(&fs::read(new.join("longshot_release.json")).unwrap()).unwrap();
    assert_eq!((note["version"].as_str(), note["program"].as_str()), (Some("v4.3.1"), Some("Longshot.exe")));
    let version: Value = serde_json::from_slice(&fs::read(new.join("version.json")).unwrap()).unwrap();
    assert_eq!(version, json!({ "id": "v4.3.1", "version": "4.3.1" }));
    assert_eq!(status.kept["longshot"].version, "4.3.0");
    // The saves are copied before either version plays what the other wrote, and stay as they are themselves.
    let save = pc.root.join(PROFILE).join(SAVE);
    let copy = |name: &str| fs::read_to_string(pc.root.join("longshot/save-backups").join(name).join("me/slot_00/progress.sav")).unwrap();
    assert_eq!(copy("before-v4.3.1"), "the forest");
    fs::write(&save, "the lake").unwrap();

    pc.run("longshot", None);
    pc.idle();
    assert_eq!(names(), [".v4.3.1", "v4.3.0"]);
    assert_eq!((copy("before-undo-of-v4.3.1").as_str(), fs::read_to_string(&save).unwrap().as_str()), ("the lake", "the lake"));
    // What Undo set aside and lacks something of it is made anew.
    fs::remove_file(versions.join(".v4.3.1/builds/default/longshot_build.json")).unwrap();
    lock(&pc.stage.args).clear();
    assert!(pc.run("longshot", Some("4.3.1")).failed.is_empty());
    pc.idle();
    assert!(!lock(&pc.stage.args).is_empty());
    assert_eq!(names(), ["v4.3.0", "v4.3.1"]);
    assert_eq!((copy("before-v4.3.1").as_str(), copy("before-v4.3.1-2").as_str()), ("the forest", "the lake"));
}

#[test]
fn without_a_copy_of_the_saves_no_version_is_swapped() {
    let pc = pc(|_| {});
    let (versions, backups) = (pc.root.join("longshot/versions"), pc.root.join("longshot/save-backups"));
    fs::write(&backups, "in the way").unwrap();
    assert!(pc.run("longshot", Some("4.3.1")).failed["longshot"].starts_with("Your saves could not be backed up"));
    pc.idle();
    assert_eq!(fs::read_dir(&versions).unwrap().count(), 1);

    fs::remove_file(&backups).unwrap();
    pc.run("longshot", Some("4.3.1"));
    fs::remove_dir_all(&backups).unwrap();
    fs::write(&backups, "in the way").unwrap();
    assert!(pc.run("longshot", None).failed["longshot"].starts_with("Your saves could not be backed up"));
    pc.idle();
    assert!(versions.join("v4.3.1").is_dir());
}

#[test]
fn a_build_undo_set_aside_is_taken_back_without_a_download_or_a_build() {
    let pc = pc(|_| {});
    let versions = pc.root.join("longshot/versions");
    pc.run("longshot", Some("4.3.1"));
    pc.idle();
    pc.run("longshot", None);
    pc.idle();
    lock(&pc.stage.web).remove(&format!("{LONGSHOT}.exe"));
    lock(&pc.stage.args).clear();
    *lock(&pc.stage.somebody) = Some("player");
    assert_eq!(pc.run("longshot", Some("4.3.1")).failed["longshot"], "Somebody started to play, so nothing was changed.");
    pc.idle();
    assert!(versions.join(".v4.3.1").is_dir());
    *lock(&pc.stage.somebody) = None;
    pc.stage.playing.store(false, SeqCst);

    let status = pc.run("longshot", Some("4.3.1"));
    pc.idle();
    assert!(status.failed.is_empty(), "{:?}", status.failed);
    assert!(lock(&pc.stage.args).is_empty());
    assert!(versions.join("v4.3.1/Longshot.exe").is_file() && !versions.join(".v4.3.1").exists());
    assert_eq!(status.kept["longshot"].version, "4.3.0");
    let done = status.finished.last().unwrap();
    assert_eq!((done.from.as_str(), done.to.as_str(), done.undo), ("4.3.0", "4.3.1", false));
    pc.run("longshot", None);
    pc.idle();
    assert!(versions.join(".v4.3.1").is_dir());
}

#[test]
fn a_build_that_fails_or_lacks_an_upscaler_leaves_no_trace() {
    let pc = pc(|_| {});
    let left = || fs::read_dir(pc.root.join("longshot/versions")).unwrap().count();
    *lock(&pc.stage.broken) = Some("player");
    assert_eq!(pc.ask("longshot", Some("4.3.1")).unwrap_err(), "player broke");
    *lock(&pc.stage.broken) = Some("build");
    *lock(&pc.stage.lines) = vec!["error The game file does not match."];
    let status = pc.run("longshot", Some("4.3.1"));
    assert_eq!(status.failed["longshot"], "Longshot could not build it: The game file does not match.");
    assert_eq!(left(), 1);
    *lock(&pc.stage.broken) = None;
    *lock(&pc.stage.upscalers) = vec![];
    assert_eq!(pc.run("longshot", Some("4.3.1")).failed["longshot"], "The new build came out without DLSS, so the old one stays.");
    pc.idle();
    assert_eq!(left(), 1);
}

#[test]
fn a_build_gets_the_upscalers_of_the_one_in_use_and_their_licences() {
    let cases: [(&[&str], &[&str]); 3] = [
        (&["dlss"], &["--upscaler", "dlss", "--accept-licenses", "nvidia"]),
        // A name this program does not know is not handed on, and the build that lacks it is not taken over.
        (&["xess", "fsr4", "new"], &["--upscaler", "fsr4,xess", "--accept-licenses", "amd,intel"]),
        (&[], &[]),
    ];
    for (had, more) in cases {
        let pc = pc(|_| {});
        build_in(&pc.root.join("longshot/versions/v4.3.0"), had);
        *lock(&pc.stage.upscalers) = had.iter().copied().filter(|u| *u != "new").collect();
        let failed = pc.run("longshot", Some("4.3.1")).failed;
        let profile = pc.root.join(PROFILE).to_string_lossy().into_owned();
        let plain = ["build", "--profile", &profile, "--output", "recomplauncher", "--compile-shaders", "most"];
        assert_eq!(*lock(&pc.stage.args), [&plain[..], more].concat());
        assert_eq!(failed.contains_key("longshot"), had.contains(&"new"), "{failed:?}");
    }
}

#[test]
fn this_program_is_replaced_by_a_copy_of_the_one_in_use_which_says_how_it_went() {
    for (word, said) in [("done", ""), ("back", ""), ("back", "Windows took the new version away.")] {
        let pc = pc(|_| {});
        pc.ask("lumagame", Some("0.1.9")).unwrap();
        pc.jobs.updates.wait();
        let folder = pc.private().join("update");
        assert_eq!(fs::read(folder.join("now.exe")).unwrap(), b"the program in use");
        assert_eq!(fs::read(folder.join("next.exe")).unwrap(), b"the next program");
        assert_eq!(*lock(&pc.stage.replaced), [folder.join("now.exe")]);

        // The helper is stopped and started by the replacement, and nothing is known until that says so.
        let again = Updates::open(&*pc.jobs.system);
        assert_eq!(again.status(&pc.jobs.update_run()).running.unwrap().part, "lumagame");
        assert_eq!(pc.ask("frames", Some("1.9.0")).unwrap_err(), "Another update is running.");
        fs::write(folder.join(word), said).unwrap();
        let status = pc.status();
        pc.idle();
        if word == "done" {
            assert_eq!(status.kept["lumagame"].version, "0.1.5");
            assert_eq!(fs::read(pc.private().join("kept/lumagame/lumapc.exe")).unwrap(), b"the program in use");
            assert_eq!(status.finished[0].to, "0.1.9");
        } else {
            assert!(status.kept.is_empty() && status.finished.is_empty());
            assert!(status.failed["lumagame"].contains(if said.is_empty() { "did not start" } else { said }));
        }
    }
    // Neither word, as after a power cut: the version that runs says it, once the replacement had its time.
    let pc = pc(|_| {});
    pc.ask("lumagame", Some("0.1.9")).unwrap();
    pc.jobs.updates.wait();
    assert!(pc.status().running.is_some());
    pc.stage.later.store(10 * 60_000, SeqCst);
    assert!(pc.status().failed.contains_key("lumagame"));
}

#[test]
fn what_was_under_way_when_the_helper_stopped_is_said_to_have_failed_and_cleared_away() {
    let pc = pc(|system| {
        let half = system.dir.path().join("longshot/versions/.v4.3.1");
        fs::create_dir_all(&half).unwrap();
        fs::create_dir_all(system.private_folder().join("update")).unwrap();
        let running = json!({ "part": "longshot", "from": "4.3.0", "to": "4.3.1", "by": "Me", "undo": false, "since": 1000, "half": half });
        let state = json!({ "running": running, "failed": {}, "finished": [], "kept": {}, "next": 0 });
        fs::write(system.private_folder().join("updates.json"), state.to_string()).unwrap();
    });
    pc.idle();
    assert_eq!(pc.status().failed["longshot"], "It was cut off, so nothing was changed.");
    assert!(!pc.root.join("longshot/versions/.v4.3.1").exists());
}
