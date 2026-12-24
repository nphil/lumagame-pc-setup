//! The part with the system's rights: a closed list of jobs, each checking its values. It is asked for over a
//! pipe that takes a job's name and values, never a command, a path or an address.

#[cfg(any(windows, test))]
pub mod loopback;
mod punktfunk;

use std::collections::BTreeMap;
#[cfg(any(windows, test))]
use std::io::{self, Read, Write};
#[cfg(not(any(windows, test)))]
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::{self, CODE_LIVES, FirstCode};
use crate::store::{self, log};
use crate::types::Millis;
pub use punktfunk::{LibGame, StreamState};

#[cfg(any(windows, test))]
pub const MAX_REQUEST: usize = 4096;
#[cfg(any(windows, test))]
const MAX_ANSWER: usize = 16 << 20;
const PICTURE: usize = 8 << 20;
/// The page asks for many pictures at once; the list they are named in is read once for them.
const LIBRARY_KEPT: Duration = Duration::from_secs(30);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ArtKind {
    Portrait,
    Hero,
    Logo,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "job", content = "values", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Job {
    /// What of Punktfunk's state `/now` shows.
    StreamStatus {},
    Library {},
    Art { id: String, kind: ArtKind },
    /// Nvidia's shader cache size for all programs; without `on` it is only looked at.
    ShaderStore { on: Option<bool> },
    /// Whether games get frame generation; without `on` it is only looked at.
    Frames { on: Option<bool> },
    /// Which way a game is started with when nothing else is asked for.
    Way { game: String, way: String },
    /// A one-time code for the first window on this PC.
    Code {},
    /// The certificate fingerprints of the devices paired with Punktfunk, and nothing else of them.
    Paired {},
}

/// Which of the helper's two pipes a request came in on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pipe {
    /// Only the service's account may open it.
    Service,
    /// Only the account that set the app up, and administrators.
    Owner,
}

impl Pipe {
    fn takes(self, job: &Job) -> bool {
        matches!(job, Job::Code {}) == (self == Pipe::Owner)
    }
}

impl Job {
    fn name(&self) -> &'static str {
        match self {
            Job::StreamStatus {} => "stream-status",
            Job::Library {} => "library",
            Job::Art { .. } => "art",
            Job::ShaderStore { .. } => "shader-store",
            Job::Frames { .. } => "frames",
            Job::Way { .. } => "way",
            Job::Code {} => "code",
            Job::Paired {} => "paired",
        }
    }

    /// Reads are asked every second while somebody looks; only what changes something is worth a line.
    fn changes(&self) -> bool {
        matches!(self, Job::ShaderStore { on: Some(_) } | Job::Frames { on: Some(_) } | Job::Way { .. } | Job::Code {})
    }
}

#[cfg(any(windows, test))]
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Ok(Value),
    Refused(String),
}

/// How the service asks the helper.
pub trait Helper: Send + Sync {
    fn ask(&self, job: &Job) -> Result<Value, String>;
}

/// What of the machine the jobs touch.
pub trait System: Send + Sync {
    /// The body of a `GET` of Punktfunk's management API on this PC.
    fn punktfunk(&self, path: &str, limit: usize) -> Result<Vec<u8>, String>;
    /// The end of Punktfunk's log.
    fn punktfunk_log(&self) -> Option<String>;
    /// What `play.exe` noted of the sizes games were drawn at.
    fn sizes(&self) -> Option<String>;
    /// `C:\ProgramData\LumaGame`: `frames` and `ways.json`.
    fn games_folder(&self) -> PathBuf;
    /// The helper's own folder, which the service only reads.
    fn private_folder(&self) -> PathBuf;
    fn shader_store(&self, set: Option<bool>) -> Result<bool, String>;
    fn file_version(&self, path: &Path) -> Option<String>;
    fn now(&self) -> Millis {
        store::now_ms()
    }
}

pub struct Jobs<S: System> {
    system: S,
    /// One job at a time.
    one: Mutex<Option<(Instant, Vec<punktfunk::Title>)>>,
}

fn game_id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 200 && !id.contains(['/', '\\', '?', '#', '%']) && !id.contains("..") && !id.chars().any(|c| c.is_control() || c == ' ')
}

impl<S: System> Jobs<S> {
    pub fn new(system: S) -> Jobs<S> {
        Jobs { system, one: Mutex::new(None) }
    }

    /// The answer to one request off a pipe.
    #[cfg(any(windows, test))]
    pub fn answer(&self, pipe: Pipe, request: &[u8]) -> Vec<u8> {
        let answer = match serde_json::from_slice::<Job>(request) {
            Ok(job) => self.run(pipe, &job).map_or_else(Answer::Refused, Answer::Ok),
            Err(e) => {
                log(&format!("refused: not a job ({e})"));
                Answer::Refused("That is not a job this PC knows.".into())
            }
        };
        serde_json::to_vec(&answer).unwrap_or_else(|_| br#"{"refused":"The answer could not be written."}"#.to_vec())
    }

    pub fn run(&self, pipe: Pipe, job: &Job) -> Result<Value, String> {
        let result = if pipe.takes(job) {
            let mut library = self.one.lock().unwrap_or_else(|e| e.into_inner());
            self.work(job, &mut library)
        } else {
            Err("That job is not for this caller.".into())
        };
        match &result {
            Ok(_) if job.changes() => log(&format!("job {}: done", job.name())),
            Err(why) => log(&format!("job {} refused: {why}", job.name())),
            Ok(_) => {}
        }
        result
    }

    fn work(&self, job: &Job, library: &mut Option<(Instant, Vec<punktfunk::Title>)>) -> Result<Value, String> {
        match job {
            Job::StreamStatus {} => to_value(&punktfunk::status(&self.system)?),
            Job::Paired {} => to_value(&punktfunk::paired(&self.system)?),
            Job::Library {} => {
                let titles = self.titles(library, true)?;
                to_value(&punktfunk::games(&self.system, titles, &self.ways()))
            }
            Job::Art { id, kind } => {
                if !game_id_ok(id) {
                    return Err("That is not a game of this PC.".into());
                }
                let titles = self.titles(library, false)?;
                let path = titles.iter().find(|t| t.id == *id).and_then(|t| t.picture(*kind)).ok_or("This game has no such picture.")?;
                let bytes = self.system.punktfunk(path, PICTURE)?;
                let kind = image_type(&bytes).ok_or("That picture is not an image.")?;
                Ok(json!({ "type": kind, "data": base64::engine::general_purpose::STANDARD.encode(bytes) }))
            }
            Job::ShaderStore { on } => Ok(json!({ "on": self.system.shader_store(*on)? })),
            Job::Frames { on } => self.frames(*on),
            Job::Way { game, way } => {
                if !game_id_ok(game) {
                    return Err("That is not a game of this PC.".into());
                }
                let titles = self.titles(library, false)?;
                let ways = punktfunk::ways_of(titles, game).ok_or("That is not a game of this PC.")?;
                if !ways.iter().any(|w| w == way) {
                    return Err("This game cannot be played that way.".into());
                }
                let mut all = self.ways();
                if way.is_empty() {
                    all.remove(game);
                } else {
                    all.insert(game.clone(), way.clone());
                }
                store::save(&self.system.games_folder().join("ways.json"), &all).map_err(|e| format!("The choice could not be saved: {e}."))?;
                Ok(json!({}))
            }
            Job::Code {} => {
                let code = auth::token();
                let first = FirstCode { hash: auth::hash(&code), until: self.system.now() + CODE_LIVES };
                store::save(&self.system.private_folder().join("first.json"), &first).map_err(|e| format!("The code could not be saved: {e}."))?;
                Ok(json!({ "code": code, "key": self.page_key() }))
            }
        }
    }

    /// The pin of the certificate the page is served with, for the window to accept it by. The helper reads
    /// it because the account that opens the window may not.
    fn page_key(&self) -> Option<String> {
        let file = std::fs::File::open(self.system.games_folder().join("pc").join("cert.pem")).ok()?;
        let mut pem = Vec::new();
        // The folder is the service's to write, so its file is not trusted to be small.
        std::io::Read::read_to_end(&mut std::io::Read::take(file, 64 * 1024), &mut pem).ok()?;
        crate::http::pin(&CertificateDer::from_pem_slice(&pem).ok()?)
    }

    fn titles<'a>(&self, kept: &'a mut Option<(Instant, Vec<punktfunk::Title>)>, fresh: bool) -> Result<&'a [punktfunk::Title], String> {
        if fresh || kept.as_ref().is_none_or(|(at, _)| at.elapsed() > LIBRARY_KEPT) {
            *kept = Some((Instant::now(), punktfunk::library(&self.system)?));
        }
        Ok(kept.as_ref().map_or(&[], |(_, t)| t))
    }

    fn ways(&self) -> BTreeMap<String, String> {
        std::fs::read(self.system.games_folder().join("ways.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// The switch is what is in the folder `frames`: set aside into `frames.off` it is off, and `play.exe`
    /// takes the library back out of the games. The folder itself stays, because Punktfunk's list of games
    /// watches it to show or hide the ways that need it.
    fn frames(&self, set: Option<bool>) -> Result<Value, String> {
        let on_at = self.system.games_folder().join("frames");
        let off_at = self.system.games_folder().join("frames.off");
        let fail = |e: io::Error| format!("Frame generation could not be switched: {e}.");
        match set {
            Some(true) if !on_at.join(LIBRARY).exists() => {
                if !off_at.join(LIBRARY).exists() {
                    return Err("Frame generation is not installed on this PC yet.".into());
                }
                std::fs::create_dir_all(&on_at).map_err(fail)?;
                move_all(&off_at, &on_at, false).map_err(fail)?;
                let _ = std::fs::remove_dir(&off_at);
            }
            Some(false) if on_at.join(LIBRARY).exists() => {
                if off_at.exists() {
                    std::fs::remove_dir_all(&off_at).map_err(fail)?;
                }
                std::fs::create_dir(&off_at).map_err(fail)?;
                move_all(&on_at, &off_at, true).map_err(fail)?;
            }
            _ => {}
        }
        let library = [&on_at, &off_at].iter().map(|d| d.join(LIBRARY)).find(|p| p.exists());
        Ok(json!({
            "on": on_at.join(LIBRARY).exists(),
            "installed": library.map(|p| self.system.file_version(&p).unwrap_or_else(|| "installed".into())),
        }))
    }
}

/// Frame generation's library.
const LIBRARY: &str = "MFGUnlocker.dll";

/// Moves what is in `from` into `to`, in place of what has the same name. The library goes first when it
/// leaves and last when it comes, so that a move cut short reads as off.
fn move_all(from: &Path, to: &Path, library_first: bool) -> io::Result<()> {
    let mut entries = std::fs::read_dir(from)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| (entry.file_name() == LIBRARY) != library_first);
    for entry in entries {
        let target = to.join(entry.file_name());
        if target.is_dir() {
            std::fs::remove_dir_all(&target)?;
        } else if target.exists() {
            std::fs::remove_file(&target)?;
        }
        std::fs::rename(entry.path(), target)?;
    }
    Ok(())
}

fn to_value<T: Serialize>(value: &T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| format!("The answer could not be written: {e}."))
}

/// Only pictures a browser shows without running anything in them.
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// A message on the pipe: its length in four bytes, then the bytes.
#[cfg(any(windows, test))]
pub fn write_frame(to: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    to.write_all(&(bytes.len() as u32).to_le_bytes())?;
    to.write_all(bytes)?;
    to.flush()
}

#[cfg(any(windows, test))]
pub fn read_frame(from: &mut impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "message too long"));
    }
    let mut bytes = vec![0; length];
    from.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Sends one job over an open pipe and waits for the answer.
#[cfg(any(windows, test))]
pub fn ask_over(pipe: &mut (impl Read + Write), job: &Job) -> Result<Value, String> {
    let talk = |pipe: &mut _| -> io::Result<Answer> {
        write_frame(pipe, &serde_json::to_vec(job).map_err(io::Error::other)?)?;
        serde_json::from_slice(&read_frame(pipe, MAX_ANSWER)?).map_err(io::Error::other)
    };
    match talk(pipe) {
        Ok(Answer::Ok(value)) => Ok(value),
        Ok(Answer::Refused(why)) => Err(why),
        Err(e) => Err(format!("The part of LumaGame that changes things broke off: {e}.")),
    }
}

/// The helper in the same process, for `lumapc run`.
impl<S: System> Helper for Jobs<S> {
    fn ask(&self, job: &Job) -> Result<Value, String> {
        self.run(if matches!(job, Job::Code {}) { Pipe::Owner } else { Pipe::Service }, job)
    }
}

/// The security of a pipe: the system owns it and has all of it; `others` may read and write, but not add
/// further pipes of the same name.
#[cfg(any(windows, test))]
pub fn pipe_security(others: &[&str]) -> String {
    others.iter().fold(String::from("O:SYD:P(A;;FA;;;SY)"), |sddl, sid| sddl + &format!("(A;;0x12019b;;;{sid})"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::punktfunk::Drawn;
    use super::*;

    pub struct TestSystem {
        pub dir: tempfile::TempDir,
        pub answers: BTreeMap<&'static str, Vec<u8>>,
        pub log: Option<String>,
        pub shader: Mutex<bool>,
    }

    impl TestSystem {
        pub fn new() -> TestSystem {
            TestSystem { dir: tempfile::tempdir().unwrap(), answers: BTreeMap::new(), log: None, shader: Mutex::new(false) }
        }
    }

    impl System for TestSystem {
        fn punktfunk(&self, path: &str, limit: usize) -> Result<Vec<u8>, String> {
            let bytes = self.answers.get(path).cloned().ok_or("Punktfunk does not answer.")?;
            if bytes.len() > limit { Err("too large".into()) } else { Ok(bytes) }
        }
        fn punktfunk_log(&self) -> Option<String> {
            self.log.clone()
        }
        fn sizes(&self) -> Option<String> {
            Some(r#"{"steam:1":{"wanted":[3840,2160],"drawn":null,"state":"small","at":1},"custom:z":{"wanted":"not a size"}}"#.into())
        }
        fn games_folder(&self) -> PathBuf {
            self.dir.path().join("LumaGame")
        }
        fn private_folder(&self) -> PathBuf {
            self.dir.path().join("helper")
        }
        fn shader_store(&self, set: Option<bool>) -> Result<bool, String> {
            let mut on = self.shader.lock().unwrap();
            *on = set.unwrap_or(*on);
            Ok(*on)
        }
        fn file_version(&self, path: &Path) -> Option<String> {
            Some(if path.ends_with("Longshot.exe") { "4.3.0" } else if path.ends_with("LosslessScaling.exe") { "3.3.0" } else { "1.8.1" }.into())
        }
        fn now(&self) -> Millis {
            1000
        }
    }

    const LIBRARY: &str = r#"[
        {"id":"steam:1","store":"steam","title":"Kena","art":{"portrait":"/api/v1/library/art/steam:1/portrait?v=1","hero":"https://example.com/x.jpg"},
         "launch":{"kind":"exec","value":"play","args":[{"name":"args","value":"steam"},{"name":"args","value":"1"},{"name":"args","value":"single"},{"name":"args","value":"/nowhere"}]},
         "stats":{"last_played_unix_ms":77}},
        {"id":"custom:z","store":"own","title":"Zelda","art":{},"launch":{"kind":"exec","value":"play","args":[{"name":"args","value":"A=1"},{"name":"args","value":"/games/versions/542ceac2e267b5d2/Longshot.exe"}]}},
        {"id":"custom:z-120","store":"own","title":"Zelda 120","art":{}},
        {"id":"steam:1-120","store":"steam","title":"Kena 120","art":{},"launch":{"kind":"exec","value":"play","args":[{"name":"args","value":"LUMAGAME_SMOOTH=/its/LosslessScaling.exe"},{"name":"args","value":"steam"}]}},
        {"id":"custom:big","store":"custom","title":"Big Picture","role":"launcher","art":{}},
        {"id":"custom:gone","store":"custom","title":"Hidden","hidden":true,"art":{}}
    ]"#;

    fn jobs() -> Jobs<TestSystem> {
        let mut system = TestSystem::new();
        system.answers.insert("/api/v1/library", LIBRARY.into());
        system.answers.insert("/api/v1/library/art/steam:1/portrait?v=1", b"<svg onload=x>".to_vec());
        Jobs::new(system)
    }

    fn refused(jobs: &Jobs<TestSystem>, pipe: Pipe, request: &str) -> Option<String> {
        match serde_json::from_slice(&jobs.answer(pipe, request.as_bytes())).unwrap() {
            Answer::Refused(why) => Some(why),
            Answer::Ok(_) => None,
        }
    }

    #[test]
    fn an_unknown_job_and_values_that_do_not_fit_are_refused() {
        let jobs = jobs();
        for bad in [
            r#"{"job":"run","values":{"command":"calc.exe"}}"#,
            r#"{"job":"frames","values":{"on":"yes"}}"#,
            r#"{"job":"frames","values":{"on":true,"path":"C:\\x"}}"#,
            r#"{"job":"shader-store","values":{"on":1}}"#,
            r#"{"job":"art","values":{"id":"steam:1","kind":"../../token"}}"#,
            r#"{"job":"way","values":{"game":"steam:1"}}"#,
            "not json",
        ] {
            assert!(refused(&jobs, Pipe::Service, bad).is_some(), "{bad}");
        }
        assert!(refused(&jobs, Pipe::Service, r#"{"job":"way","values":{"game":"steam:1","way":"rt"}}"#).is_some(), "Kena has no ray tracing way");
        assert!(refused(&jobs, Pipe::Service, r#"{"job":"way","values":{"game":"steam:404","way":""}}"#).is_some());
        assert!(refused(&jobs, Pipe::Service, r#"{"job":"art","values":{"id":"..","kind":"hero"}}"#).is_some());
    }

    #[test]
    fn each_pipe_takes_only_its_own_jobs() {
        let jobs = jobs();
        assert!(refused(&jobs, Pipe::Service, r#"{"job":"code","values":{}}"#).is_some());
        assert!(refused(&jobs, Pipe::Owner, r#"{"job":"frames","values":{"on":false}}"#).is_some());
        assert!(refused(&jobs, Pipe::Owner, r#"{"job":"code","values":{}}"#).is_none());
    }

    #[test]
    fn a_pipe_is_the_systems_and_others_may_not_add_to_it() {
        let sddl = pipe_security(&["S-1-5-80-1"]);
        assert_eq!(sddl, "O:SYD:P(A;;FA;;;SY)(A;;0x12019b;;;S-1-5-80-1)");
        // 0x4 is "add another pipe of this name"; a caller must not have it.
        assert_eq!(0x12019b & 0x4, 0);
    }

    /// Both ends of a pipe in one: what is written is answered by the jobs when the answer is read.
    struct Wire<'a> {
        jobs: &'a Jobs<TestSystem>,
        sent: Vec<u8>,
        back: Option<io::Cursor<Vec<u8>>>,
    }

    impl Write for Wire<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.sent.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for Wire<'_> {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            let back = match &mut self.back {
                Some(back) => back,
                None => {
                    let request = read_frame(&mut io::Cursor::new(&self.sent), MAX_REQUEST)?;
                    let mut answer = Vec::new();
                    write_frame(&mut answer, &self.jobs.answer(Pipe::Service, &request))?;
                    self.back.insert(io::Cursor::new(answer))
                }
            };
            back.read(into)
        }
    }

    #[test]
    fn a_job_goes_over_the_wire_and_its_answer_or_refusal_comes_back() {
        let jobs = jobs();
        let ask = |job: Job| ask_over(&mut Wire { jobs: &jobs, sent: Vec::new(), back: None }, &job);
        assert_eq!(ask(Job::ShaderStore { on: Some(true) }), Ok(json!({ "on": true })));
        assert_eq!(ask(Job::Code {}), Err("That job is not for this caller.".into()));
    }

    #[test]
    fn a_message_that_lies_about_its_length_is_refused() {
        let mut lying = io::Cursor::new((u32::MAX).to_le_bytes().to_vec());
        assert!(read_frame(&mut lying, MAX_REQUEST).is_err());
        let mut short = io::Cursor::new([10, 0, 0, 0, 1, 2]);
        assert!(read_frame(&mut short, MAX_REQUEST).is_err());
    }

    #[test]
    fn the_first_code_is_kept_as_a_hash() {
        let jobs = jobs();
        let code = jobs.run(Pipe::Owner, &Job::Code {}).unwrap()["code"].as_str().unwrap().to_string();
        let kept = std::fs::read_to_string(jobs.system.private_folder().join("first.json")).unwrap();
        assert!(!kept.contains(&code) && kept.contains(&auth::hash(&code)));
        // With the service's certificate there, the code comes with what the window pins.
        let folder = jobs.system.games_folder().join("pc");
        let (certificate, _) = crate::http::certificate(&folder, vec!["localhost".into()]).unwrap();
        let answer = jobs.run(Pipe::Owner, &Job::Code {}).unwrap();
        assert_eq!(answer["key"].as_str(), crate::http::pin(&certificate).as_deref());
    }

    #[test]
    fn frames_off_sets_aside_what_is_in_the_folder_and_on_puts_it_back() {
        let jobs = jobs();
        let switch = |on| jobs.run(Pipe::Service, &Job::Frames { on: Some(on) });
        assert!(switch(true).is_err(), "not installed");
        let folder = jobs.system.games_folder().join("frames");
        let aside = jobs.system.games_folder().join("frames.off");
        std::fs::create_dir_all(folder.join("more")).unwrap();
        std::fs::write(folder.join("MFGUnlocker.dll"), "x").unwrap();
        std::fs::write(folder.join("more").join("a.ini"), "a").unwrap();
        std::fs::create_dir_all(&aside).unwrap();
        std::fs::write(aside.join("left.old"), "old").unwrap();

        // Twice off: the second must not empty what the first set aside.
        for _ in 0..2 {
            assert_eq!(switch(false).unwrap(), json!({"on": false, "installed": "1.8.1"}));
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "the folder stays, empty");
        assert!(aside.join("more").join("a.ini").exists() && !aside.join("left.old").exists());
        assert_eq!(switch(true).unwrap()["on"], true);
        assert!(folder.join("MFGUnlocker.dll").exists() && folder.join("more").join("a.ini").exists() && !aside.exists());

        // As it was left before the folder had to stay: renamed as a whole.
        std::fs::rename(&folder, &aside).unwrap();
        assert_eq!(switch(true).unwrap()["on"], true);
        assert!(folder.join("MFGUnlocker.dll").exists());
    }

    #[test]
    fn the_library_joins_ways_skips_what_is_no_game_and_keeps_the_choice() {
        let jobs = jobs();
        jobs.run(Pipe::Service, &Job::Way { game: "custom:z".into(), way: "120".into() }).unwrap();
        let games: Vec<LibGame> = serde_json::from_value(jobs.run(Pipe::Service, &Job::Library {}).unwrap()).unwrap();
        assert_eq!(games.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["steam:1", "custom:z"]);
        let (kena, zelda) = (&games[0], &games[1]);
        assert_eq!((kena.ways.clone(), kena.last_played, kena.art.clone()), (vec!["".to_string(), "120".into()], Some(77), vec![ArtKind::Portrait]));
        assert_eq!((kena.scaling.as_deref(), zelda.scaling.as_deref()), (Some("3.3.0"), None));
        assert_eq!((kena.size, zelda.size), (Some(Drawn { wanted: [3840, 2160], drawn: None, right: false }), None));
        assert_eq!((zelda.ways.clone(), zelda.way.as_str(), zelda.longshot.as_deref()), (vec!["".into(), "120".into()], "120", Some("4.3.0")));
    }

    #[test]
    fn a_picture_that_is_no_image_is_refused() {
        let jobs = jobs();
        assert!(jobs.run(Pipe::Service, &Job::Art { id: "steam:1".into(), kind: ArtKind::Portrait }).is_err());
        assert!(jobs.run(Pipe::Service, &Job::Art { id: "steam:1".into(), kind: ArtKind::Hero }).is_err(), "not served by Punktfunk");
    }
}
