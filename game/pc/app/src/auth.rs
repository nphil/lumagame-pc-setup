//! Who is in and how one gets in (docs/lumagame/pc-app.md, "Getting in"). The PC keeps only the SHA-256 of a
//! token; every time is passed in, so that expiry and the closed door can be tried without waiting.

use std::fmt::Write as _;
use std::net::IpAddr;
use std::path::PathBuf;

use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;

use crate::store::{self, log};
use crate::types::{self, Millis};

pub const COOKIE: &str = "lumapc";
pub const CODE_LIVES: Millis = 2 * 60_000;
const WRONG_ALLOWED: usize = 5;
const CLOSED_FOR: Millis = 10 * 60_000;
const ASKS_AT_ONCE: usize = 5;
const ASKS_A_MINUTE: usize = 5;
const DEVICES: usize = 50;
const OWN_WINDOW: &str = "This PC";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Read,
    Suggest,
    Change,
    Admin,
}

/// Whether somebody who may do `may` may do what takes `need`. Who may change may also write an idea, and
/// everyone who is in may read.
pub fn allows(may: &[Scope], need: Scope) -> bool {
    match need {
        Scope::Read => !may.is_empty(),
        Scope::Suggest => may.contains(&Scope::Suggest) || may.contains(&Scope::Change),
        other => may.contains(&other),
    }
}

/// What a device may do when nobody chose otherwise.
pub fn usual(kind: &str) -> Vec<Scope> {
    match kind {
        "window" => vec![Scope::Read, Scope::Change, Scope::Admin],
        "agent" => vec![Scope::Read, Scope::Suggest],
        _ => vec![Scope::Read, Scope::Change],
    }
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    // Only a broken system fails here, and then nothing may be handed out.
    SystemRandom::new().fill(&mut bytes).expect("the system has no random numbers");
    bytes
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// 256 random bits.
pub fn token() -> String {
    hex(&random::<32>())
}

/// Six digits, each as likely as the others.
fn code() -> String {
    loop {
        let n = u32::from_le_bytes(random::<4>());
        if n < 4_294 * 1_000_000 {
            let n = n % 1_000_000;
            return format!("{:03} {:03}", n / 1000, n % 1000);
        }
    }
}

pub fn hash(secret: &str) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, secret.as_bytes()).as_ref())
}

fn same(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Stored {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub may: Vec<Scope>,
    pub since: Millis,
    pub used: Millis,
    pub hash: String,
}

/// The one-time code of the PC's own window, made by `lumapc code` through the helper.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FirstCode {
    pub hash: String,
    pub until: Millis,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    devices: Vec<Stored>,
    next: u64,
    used_first: Option<String>,
}

#[derive(PartialEq)]
enum AskState {
    Waiting,
    /// The token is held here until the asking device fetches it, then forgotten.
    Allowed(String),
    Refused,
}

struct Ask {
    handle: String,
    public: String,
    name: String,
    kind: String,
    code: String,
    until: Millis,
    state: AskState,
    from: IpAddr,
    expiry_counted: bool,
}

#[derive(Debug, PartialEq)]
pub enum Refusal {
    /// The door is closed after too many wrong asks.
    Closed,
    TooMany,
    Invalid(&'static str),
    Unknown,
}

#[derive(Debug, PartialEq)]
pub enum Poll {
    Waiting,
    Expired,
    Refused,
    Allowed { token: String, kind: String },
}

pub struct Keys {
    path: PathBuf,
    kept: Kept,
    asks: Vec<Ask>,
    next_ask: u64,
    wrong: Vec<Millis>,
    closed_until: Millis,
    recent: Vec<(IpAddr, Millis)>,
}

fn clean_name(name: &str) -> Result<String, Refusal> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err(Refusal::Invalid("A device needs a name of at most 40 characters."));
    }
    Ok(name.to_string())
}

impl Keys {
    pub fn open(path: PathBuf) -> Keys {
        let kept = store::load(&path);
        Keys { path, kept, asks: Vec::new(), next_ask: 1, wrong: Vec::new(), closed_until: 0, recent: Vec::new() }
    }

    fn save(&self) {
        if let Err(e) = store::save(&self.path, &self.kept) {
            log(&format!("the list of devices could not be written: {e}"));
        }
    }

    fn closed(&self, now: Millis) -> bool {
        now < self.closed_until
    }

    fn count_wrong(&mut self, now: Millis) {
        self.wrong.retain(|&t| now.saturating_sub(t) < CLOSED_FOR);
        self.wrong.push(now);
        if self.wrong.len() >= WRONG_ALLOWED {
            self.closed_until = now + CLOSED_FOR;
            self.wrong.clear();
            log("too many wrong asks: nobody new gets in for ten minutes");
        }
    }

    fn sweep(&mut self, now: Millis) {
        let mut expired = 0;
        for ask in &mut self.asks {
            if ask.until <= now && ask.state == AskState::Waiting && !ask.expiry_counted {
                ask.expiry_counted = true;
                expired += 1;
            }
        }
        for _ in 0..expired {
            self.count_wrong(now);
        }
        self.asks.retain(|a| now < a.until + CODE_LIVES);
        self.recent.retain(|&(_, t)| now.saturating_sub(t) < 60_000);
    }

    /// A device asks to be let in. Returns the secret it polls with, the code to compare and until when.
    pub fn ask(&mut self, name: &str, kind: &str, from: IpAddr, now: Millis) -> Result<(String, String, Millis), Refusal> {
        self.sweep(now);
        if self.closed(now) {
            return Err(Refusal::Closed);
        }
        if !matches!(kind, "window" | "browser" | "tv" | "agent") {
            return Err(Refusal::Invalid("That kind of device is not known."));
        }
        let name = clean_name(name)?;
        let waiting = self.asks.iter().filter(|a| a.state == AskState::Waiting && a.until > now).count();
        if waiting >= ASKS_AT_ONCE || self.recent.iter().filter(|(a, _)| *a == from).count() >= ASKS_A_MINUTE {
            return Err(Refusal::TooMany);
        }
        self.recent.push((from, now));
        let handle = hex(&random::<16>());
        let code = code();
        let until = now + CODE_LIVES;
        let public = format!("p{}", self.next_ask);
        self.next_ask += 1;
        self.asks.push(Ask { handle: hash(&handle), public, name, kind: kind.into(), code: code.clone(), until, state: AskState::Waiting, from, expiry_counted: false });
        Ok((handle, code, until))
    }

    pub fn poll(&mut self, handle: &str, from: IpAddr, now: Millis) -> Result<Poll, Refusal> {
        self.sweep(now);
        let wanted = hash(handle);
        let found = self.asks.iter().position(|a| same(&a.handle, &wanted) && a.from == from);
        // A handle that is not known is no guess at a code (128 random bits are not guessed): a page that waited when
        // the service started again asks with one.
        let Some(i) = found else { return Err(Refusal::Unknown) };
        Ok(match &self.asks[i].state {
            AskState::Refused => Poll::Refused,
            AskState::Waiting if self.asks[i].until <= now => Poll::Expired,
            AskState::Waiting => Poll::Waiting,
            AskState::Allowed(_) => {
                let ask = self.asks.remove(i);
                let AskState::Allowed(token) = ask.state else { return Err(Refusal::Unknown) };
                Poll::Allowed { token, kind: ask.kind }
            }
        })
    }

    pub fn asking(&mut self, now: Millis) -> Vec<types::Asking> {
        self.sweep(now);
        self.asks
            .iter()
            .filter(|a| a.state == AskState::Waiting && a.until > now)
            .map(|a| types::Asking { id: a.public.clone(), name: a.name.clone(), code: a.code.clone(), until: a.until })
            .collect()
    }

    fn admit(&mut self, name: String, kind: &str, may: Vec<Scope>, now: Millis) -> Result<(String, String), Refusal> {
        if self.kept.devices.len() >= DEVICES {
            return Err(Refusal::Invalid("The list of devices is full. Remove one first."));
        }
        if may.is_empty() {
            return Err(Refusal::Invalid("A device has to be allowed to do something."));
        }
        let secret = token();
        self.kept.next += 1;
        let id = format!("d{}", self.kept.next);
        self.kept.devices.push(Stored { id: id.clone(), name, kind: kind.into(), may, since: now, used: now, hash: hash(&secret) });
        self.save();
        Ok((id, secret))
    }

    /// Somebody who is in compared the code and allows the device.
    pub fn allow(&mut self, public: &str, may: Option<Vec<Scope>>, now: Millis) -> Result<(), Refusal> {
        self.sweep(now);
        let i = self.asks.iter().position(|a| a.public == public && a.state == AskState::Waiting && a.until > now).ok_or(Refusal::Unknown)?;
        let (name, kind) = (self.asks[i].name.clone(), self.asks[i].kind.clone());
        let may = may.unwrap_or_else(|| usual(&kind));
        let (_, secret) = self.admit(name, &kind, may, now)?;
        self.asks[i].state = AskState::Allowed(secret);
        Ok(())
    }

    /// Ends a device that is in, or refuses one that asks.
    pub fn remove(&mut self, id: &str, now: Millis) -> Result<(), Refusal> {
        if let Some(ask) = self.asks.iter_mut().find(|a| a.public == id && a.state == AskState::Waiting) {
            ask.state = AskState::Refused;
            self.count_wrong(now);
            return Ok(());
        }
        let before = self.kept.devices.len();
        self.kept.devices.retain(|d| d.id != id);
        if self.kept.devices.len() == before {
            return Err(Refusal::Unknown);
        }
        self.save();
        Ok(())
    }

    /// A token for an agent, made on a device with `admin`.
    pub fn agent(&mut self, name: &str, may: Option<Vec<Scope>>, now: Millis) -> Result<(String, String), Refusal> {
        let name = clean_name(name)?;
        self.admit(name, "agent", may.unwrap_or_else(|| usual("agent")), now)
    }

    /// The one-time address of the PC's own window. Returns its token and the ids of the window it replaces:
    /// every start of the app comes with a new code, and there is only one such window.
    pub fn first(&mut self, given: &str, first: Option<&FirstCode>, now: Millis) -> Result<(String, Vec<String>), Refusal> {
        if self.closed(now) {
            return Err(Refusal::Closed);
        }
        let given = hash(given);
        match first {
            Some(first) if same(&first.hash, &given) && now < first.until && self.kept.used_first.as_deref() != Some(&given) => {
                self.kept.used_first = Some(given);
                let own = |d: &Stored| d.kind == "window" && d.name == OWN_WINDOW;
                let ended = self.kept.devices.iter().filter(|d| own(d)).map(|d| d.id.clone()).collect();
                self.kept.devices.retain(|d| !own(d));
                let (_, secret) = self.admit(OWN_WINDOW.into(), "window", usual("window"), now)?;
                Ok((secret, ended))
            }
            _ => {
                self.count_wrong(now);
                Err(Refusal::Unknown)
            }
        }
    }

    /// The device a token belongs to.
    pub fn check(&mut self, secret: &str, now: Millis) -> Option<Stored> {
        let given = hash(secret);
        // All of them are compared, so that the time taken says nothing about which one was near.
        let mut found = None;
        for (i, device) in self.kept.devices.iter().enumerate() {
            if same(&device.hash, &given) {
                found = Some(i);
            }
        }
        let device = &mut self.kept.devices[found?];
        // A day of last use is enough; writing on every request would wear the disk for nothing.
        if now.saturating_sub(device.used) > 10 * 60_000 {
            device.used = now;
            let device = device.clone();
            self.save();
            return Some(device);
        }
        Some(device.clone())
    }

    pub fn list(&self, me: &str) -> Vec<types::Device> {
        self.kept
            .devices
            .iter()
            .map(|d| types::Device { id: d.id.clone(), name: d.name.clone(), kind: d.kind.clone(), may: d.may.clone(), since: d.since, used: d.used, me: d.id == me })
            .collect()
    }
}

/// The name in a `Host` header, without its port.
fn host_name(header: &str) -> String {
    let name = match header.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(""),
        None => match header.rsplit_once(':') {
            Some((name, port)) if !name.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) => name,
            _ => header,
        },
    };
    name.trim_end_matches('.').to_ascii_lowercase()
}

/// A page elsewhere can point a name of its own at the PC; only the PC's names are answered.
pub fn host_is_ours(header: &str, ours: &[String]) -> bool {
    let name = host_name(header);
    !name.is_empty() && ours.iter().any(|o| o.eq_ignore_ascii_case(&name))
}

/// A browser names where a request comes from. A foreign one is refused, and what changes something by a
/// cookie has to name it, so that a page elsewhere cannot use a browser that is in.
pub fn origin_is_ours(origin: Option<&str>, host: &str, changes: bool, by_cookie: bool) -> bool {
    match origin {
        Some(origin) => origin.strip_prefix("https://").is_some_and(|o| o.eq_ignore_ascii_case(host)),
        None => !(changes && by_cookie),
    }
}

pub fn cookie(header: &str) -> Option<&str> {
    header.split(';').filter_map(|part| part.trim().split_once('=')).find(|(name, _)| *name == COOKIE).map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 20));
    const THERE: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 21));

    fn keys() -> (tempfile::TempDir, Keys) {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::open(dir.path().join("devices.json"));
        (dir, keys)
    }

    #[test]
    fn an_allowed_device_gets_its_token_once_and_only_its_hash_is_kept() {
        let (dir, mut keys) = keys();
        let (handle, code, _) = keys.ask("Phone", "browser", HERE, 0).unwrap();
        assert_eq!(code.len(), 7);
        assert_eq!(keys.poll(&handle, HERE, 1), Ok(Poll::Waiting));
        let id = keys.asking(1)[0].id.clone();
        keys.allow(&id, None, 2).unwrap();
        let Ok(Poll::Allowed { token, .. }) = keys.poll(&handle, HERE, 3) else { panic!("not allowed") };
        assert_eq!(token.len(), 64);
        assert_eq!(keys.poll(&handle, HERE, 4), Err(Refusal::Unknown));
        assert_eq!(keys.check(&token, 4).unwrap().may, [Scope::Read, Scope::Change]);
        assert!(keys.check(&format!("{token}0"), 4).is_none());
        assert!(!std::fs::read_to_string(dir.path().join("devices.json")).unwrap().contains(&token));
    }

    #[test]
    fn somebody_else_cannot_fetch_the_token_of_an_allowed_device() {
        let (_dir, mut keys) = keys();
        let (handle, _, _) = keys.ask("Phone", "browser", HERE, 0).unwrap();
        keys.allow("p1", None, 1).unwrap();
        assert_eq!(keys.poll(&handle, THERE, 2), Err(Refusal::Unknown));
        assert_eq!(keys.poll("p1", HERE, 2), Err(Refusal::Unknown), "the id in the list is not the secret");
    }

    #[test]
    fn a_code_lives_two_minutes() {
        let (_dir, mut keys) = keys();
        let (handle, _, until) = keys.ask("Phone", "browser", HERE, 0).unwrap();
        assert_eq!(until, CODE_LIVES);
        assert_eq!(keys.allow("p1", None, CODE_LIVES), Err(Refusal::Unknown));
        assert_eq!(keys.poll(&handle, HERE, CODE_LIVES), Ok(Poll::Expired));
        assert!(keys.asking(CODE_LIVES).is_empty());
    }

    #[test]
    fn a_page_that_waited_over_a_restart_closes_no_door() {
        let (_dir, mut keys) = keys();
        for i in 0..20 {
            assert_eq!(keys.poll("from before", HERE, i), Err(Refusal::Unknown));
        }
        assert!(keys.ask("Phone", "browser", HERE, 20).is_ok());
    }

    #[test]
    fn five_wrong_asks_close_the_door_for_ten_minutes() {
        let (_dir, mut keys) = keys();
        for i in 0..5 {
            assert_eq!(keys.first("guess", None, i), Err(Refusal::Unknown));
        }
        assert_eq!(keys.ask("Phone", "browser", HERE, 10), Err(Refusal::Closed));
        assert_eq!(keys.first("x", None, 10), Err(Refusal::Closed));
        assert!(keys.ask("Phone", "browser", HERE, 5 + CLOSED_FOR).is_ok());
    }

    #[test]
    fn refused_and_expired_asks_count_as_wrong() {
        let (_dir, mut keys) = keys();
        for i in 0..3 {
            keys.ask("Phone", "browser", HERE, i).unwrap();
            keys.remove(&format!("p{}", i + 1), i).unwrap();
        }
        keys.ask("Phone", "browser", THERE, 10).unwrap();
        keys.ask("Phone", "browser", THERE, 10).unwrap();
        assert_eq!(keys.ask("Phone", "browser", HERE, 10 + CODE_LIVES), Err(Refusal::Closed));
    }

    #[test]
    fn asking_is_limited_by_address_and_in_all() {
        let (_dir, mut keys) = keys();
        for i in 0..5 {
            keys.ask("Phone", "browser", HERE, i).unwrap();
        }
        assert_eq!(keys.ask("Phone", "browser", HERE, 6), Err(Refusal::TooMany));
        assert_eq!(keys.ask("Phone", "browser", THERE, 6), Err(Refusal::TooMany), "five wait already");
        for i in 0..4 {
            keys.allow(&format!("p{}", i + 1), None, 7).unwrap();
        }
        assert!(keys.ask("Phone", "browser", THERE, 8).is_ok());
        assert_eq!(keys.ask("Phone", "browser", HERE, 9), Err(Refusal::TooMany), "this address asked five times this minute");
        assert!(keys.ask("Phone", "browser", HERE, 61_000).is_ok());
    }

    #[test]
    fn the_first_window_needs_the_code_within_its_time_and_only_once() {
        let (_dir, mut keys) = keys();
        let code = token();
        let first = FirstCode { hash: hash(&code), until: CODE_LIVES };
        assert_eq!(keys.first("wrong", Some(&first), 1), Err(Refusal::Unknown));
        assert_eq!(keys.first(&code, Some(&first), CODE_LIVES), Err(Refusal::Unknown));
        let (secret, ended) = keys.first(&code, Some(&first), 2).unwrap();
        assert!(ended.is_empty());
        assert_eq!(keys.check(&secret, 3).unwrap().may, usual("window"));
        assert_eq!(keys.first(&code, Some(&first), 4), Err(Refusal::Unknown));
    }

    #[test]
    fn the_next_start_of_the_app_replaces_the_window_and_nothing_else() {
        let (_dir, mut keys) = keys();
        let open = |keys: &mut Keys, now| {
            let code = token();
            let first = FirstCode { hash: hash(&code), until: now + CODE_LIVES };
            keys.first(&code, Some(&first), now).unwrap()
        };
        // Another device that may do as much as the PC's own window.
        keys.ask("Office PC", "window", HERE, 0).unwrap();
        keys.allow("p1", None, 1).unwrap();
        let (first, _) = open(&mut keys, 2);
        let id = keys.check(&first, 3).unwrap().id;
        let (second, ended) = open(&mut keys, 4);
        assert_eq!(ended, [id]);
        assert!(keys.check(&first, 5).is_none(), "the old token ends");
        assert!(keys.check(&second, 5).is_some());
        let names: Vec<String> = keys.list("").into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["Office PC", "This PC"]);
    }

    #[test]
    fn an_ended_device_is_out_also_after_a_restart() {
        let (dir, mut keys) = keys();
        let (id, secret) = keys.agent("Claude", None, 0).unwrap();
        assert_eq!(keys.check(&secret, 1).unwrap().may, [Scope::Read, Scope::Suggest]);
        keys.remove(&id, 2).unwrap();
        assert!(Keys::open(dir.path().join("devices.json")).check(&secret, 3).is_none());
    }

    #[test]
    fn scopes() {
        assert!(allows(&[Scope::Change], Scope::Read));
        assert!(allows(&[Scope::Change], Scope::Suggest));
        assert!(!allows(&[Scope::Read, Scope::Suggest], Scope::Change));
        assert!(!allows(&[Scope::Change], Scope::Admin));
        assert!(!allows(&[], Scope::Read));
    }

    #[test]
    fn only_the_pcs_own_names_are_answered() {
        let ours = ["gaming-pc".to_string(), "192.168.1.5".into(), "::1".into(), "pc.example.net".into()];
        for good in ["gaming-pc:47700", "GAMING-PC", "192.168.1.5:47700", "[::1]:47700", "pc.example.net."] {
            assert!(host_is_ours(good, &ours), "{good}");
        }
        for bad in ["evil.example", "gaming-pc.evil.example", "192.168.1.50", "", ":47700"] {
            assert!(!host_is_ours(bad, &ours), "{bad}");
        }
    }

    #[test]
    fn a_foreign_origin_and_a_cookie_without_one_are_refused() {
        let host = "gaming-pc:47700";
        assert!(origin_is_ours(Some("https://gaming-pc:47700"), host, true, true));
        assert!(!origin_is_ours(Some("https://evil.example"), host, false, false));
        assert!(!origin_is_ours(Some("http://gaming-pc:47700"), host, true, true));
        assert!(!origin_is_ours(Some("null"), host, true, false));
        assert!(!origin_is_ours(None, host, true, true));
        assert!(origin_is_ours(None, host, true, false), "an agent with its token names none");
        assert!(origin_is_ours(None, host, false, true));
    }

    #[test]
    fn the_cookie_is_found_among_others() {
        assert_eq!(cookie("a=1; lumapc=abc; b=2"), Some("abc"));
        assert_eq!(cookie("notlumapc=abc"), None);
    }
}
