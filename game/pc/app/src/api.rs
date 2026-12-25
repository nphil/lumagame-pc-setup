//! The API and the page. Every request passes the same gate: the PC's own name in `Host`, no foreign
//! `Origin`, and for all but getting in and the page, a token that may do what is asked.

use std::net::IpAddr;

use bytes::Bytes;
use hyper::{Method, Request};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use tokio::sync::mpsc;

use crate::app::{App, Fail, NewIdea, json as to_json};
use crate::auth::{self, COOKIE, Poll, Refusal, Scope, allows};
use crate::helper::ArtKind;
use crate::shelf::Action;
use crate::store::now_ms;
use crate::{mcp, page};

pub enum Body {
    Full(Bytes),
    Events(mpsc::Receiver<Bytes>),
}

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Body,
}

/// Somebody who is in.
pub struct Caller {
    pub id: String,
    pub may: Vec<Scope>,
    /// How a change says who asked: a person's device is the owner, an agent goes by its name.
    pub by: String,
}

impl Caller {
    pub fn need(&self, scope: Scope) -> Result<(), Fail> {
        if allows(&self.may, scope) { Ok(()) } else { Err(Fail(403, "This device may not do that.".into())) }
    }
}

impl Reply {
    pub fn new(status: u16, kind: &str, body: impl Into<Bytes>) -> Reply {
        Reply { status, headers: vec![("content-type", kind.to_string())], body: Body::Full(body.into()) }
    }

    fn with(mut self, name: &'static str, value: impl Into<String>) -> Reply {
        self.headers.push((name, value.into()));
        self
    }

    fn json(status: u16, body: String) -> Reply {
        Reply::new(status, "application/json", body)
    }

    pub fn error(status: u16, why: &str) -> Reply {
        Reply::json(status, json!({ "error": why }).to_string())
    }
}

impl From<Fail> for Reply {
    fn from(fail: Fail) -> Reply {
        Reply::error(fail.0, &fail.1)
    }
}

fn refusal(why: Refusal) -> Fail {
    match why {
        Refusal::Closed => Fail(429, "Too many wrong asks. Nobody new gets in for ten minutes.".into()),
        Refusal::TooMany => Fail(429, "Too many are asking at once. Try again in a minute.".into()),
        Refusal::Invalid(why) => Fail(400, why.into()),
        Refusal::Unknown => Fail(404, "That is not known any more.".into()),
    }
}

const SECURITY: [(&str, &str); 3] = [
    (
        "content-security-policy",
        "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
    ),
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "no-referrer"),
];

/// An answer of the server itself, with the headers every answer has.
pub fn refuse(status: u16, why: &str) -> Reply {
    secured(Reply::error(status, why))
}

pub fn handle(app: &App, request: &Request<Vec<u8>>, from: IpAddr) -> Reply {
    secured(route(app, request, from).unwrap_or_else(Reply::from))
}

fn secured(mut reply: Reply) -> Reply {
    reply.headers.extend(SECURITY.map(|(n, v)| (n, v.to_string())));
    if !reply.headers.iter().any(|(n, _)| *n == "cache-control") {
        reply.headers.push(("cache-control", "no-store".into()));
    }
    reply
}

fn header<'a>(request: &'a Request<Vec<u8>>, name: &str) -> Option<&'a str> {
    request.headers().get(name)?.to_str().ok()
}

fn caller(app: &App, request: &Request<Vec<u8>>) -> (Option<Caller>, bool) {
    let bearer = header(request, "authorization").and_then(|v| v.strip_prefix("Bearer "));
    let cookie = header(request, "cookie").and_then(auth::cookie);
    let caller = bearer.or(cookie).and_then(|token| app.keys.lock().unwrap_or_else(|e| e.into_inner()).check(token, now_ms()));
    let by_cookie = bearer.is_none() && cookie.is_some();
    let caller = caller.map(|d| {
        let by = if d.kind == "agent" { d.name } else { "Owner".into() };
        Caller { id: d.id, may: d.may, by }
    });
    (caller, by_cookie)
}

/// Whether the request carries the token of a device that is in.
pub fn knows(app: &App, request: &Request<Vec<u8>>) -> bool {
    caller(app, request).0.is_some()
}

/// Who asks on the TV's port. A request with a token is judged by the token alone; one without, by the
/// certificate the connection holds the key of: paired with Punktfunk, it may read.
pub fn tv_caller(app: &App, request: &Request<Vec<u8>>, certificate: &str) -> Option<Caller> {
    if header(request, "authorization").is_some() || header(request, "cookie").and_then(auth::cookie).is_some() {
        return caller(app, request).0;
    }
    app.paired(certificate).then(|| Caller { id: String::new(), may: vec![Scope::Read], by: "TV".into() })
}

/// The TV's port answers what `/now` shows and the shelf: looking, and the jobs on a game or a tool. Nothing
/// else.
pub fn handle_tv(app: &App, request: &Request<Vec<u8>>, caller: Option<Caller>) -> Reply {
    let answer = || {
        if !auth::host_is_ours(header(request, "host").unwrap_or(""), &app.names()) {
            return Err(Fail(403, "This PC does not answer to that name.".into()));
        }
        let get = matches!(*request.method(), Method::GET | Method::HEAD);
        let parts: Vec<&str> = request.uri().path().split('/').skip(1).collect();
        let paired = || {
            let caller = caller.as_ref().ok_or_else(|| Fail(401, "This TV is not paired with the PC.".into()))?;
            caller.need(Scope::Read).map(|()| caller)
        };
        match parts.as_slice() {
            ["api", "v1", "now"] if get => {
                paired()?;
                Ok(Reply::json(200, to_json(&app.now())))
            }
            ["api", "v1", "shelf"] if get => {
                paired()?;
                Ok(Reply::json(200, to_json(&app.shelf()?)))
            }
            ["api", "v1", "shelf", id, action] if *request.method() == Method::POST => {
                let caller = paired()?;
                // A paired TV has no token and is there for these jobs; a token is held to what it may do.
                if !caller.id.is_empty() {
                    caller.need(Scope::Change)?;
                }
                tend(app, request, &caller.by, id, action)
            }
            _ => Err(Fail(404, "There is nothing here.".into())),
        }
    };
    secured(answer().unwrap_or_else(Reply::from))
}

/// What a job on a game or a tool is asked with.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Asked {
    seen: Option<String>,
    drive: Option<String>,
}

fn tend(app: &App, request: &Request<Vec<u8>>, by: &str, id: &str, action: &str) -> Result<Reply, Fail> {
    let action = Action::word(action).ok_or_else(|| Fail(404, "That cannot be done with a game.".into()))?;
    let id = decode(id).ok_or_else(|| Fail(404, "There is no such game.".into()))?;
    let asked: Asked = read_or_default(request)?;
    let shelf = app.tend(by, &id, action, asked.seen.as_deref(), asked.drive)?;
    Ok(Reply::json(202, to_json(&shelf)))
}

fn read<T: DeserializeOwned>(request: &Request<Vec<u8>>) -> Result<T, Fail> {
    serde_json::from_slice(request.body()).map_err(|_| Fail(400, "That request is not understood.".into()))
}

/// The same, where there may be no body at all.
fn read_or_default<T: DeserializeOwned + Default>(request: &Request<Vec<u8>>) -> Result<T, Fail> {
    if request.body().is_empty() { Ok(T::default()) } else { read(request) }
}

/// One part of an address, as it was before it was written into it.
fn decode(part: &str) -> Option<String> {
    let mut out = Vec::with_capacity(part.len());
    let mut bytes = part.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

fn session(token: &str) -> String {
    format!("{COOKIE}={token}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=31536000")
}

fn route(app: &App, request: &Request<Vec<u8>>, from: IpAddr) -> Result<Reply, Fail> {
    let host = header(request, "host").unwrap_or("");
    if !auth::host_is_ours(host, &app.names()) {
        return Err(Fail(403, "This PC does not answer to that name.".into()));
    }
    let method = request.method();
    let changes = !matches!(*method, Method::GET | Method::HEAD);
    let (caller, by_cookie) = caller(app, request);
    if !auth::origin_is_ours(header(request, "origin"), host, changes, by_cookie) {
        return Err(Fail(403, "That request comes from another site.".into()));
    }
    let path = request.uri().path();
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    let is_get = *method == Method::GET || *method == Method::HEAD;
    match parts.as_slice() {
        ["api", "v1", rest @ ..] => api(app, request, rest, caller, from),
        ["first", code] if is_get => {
            let first = app.first_code();
            let (token, ended) = app.keys.lock().unwrap_or_else(|e| e.into_inner()).first(code, first.as_ref(), now_ms()).map_err(refusal)?;
            for id in ended {
                app.drop_listeners(&id);
            }
            app.publish_devices();
            Ok(Reply::new(303, "text/plain", "").with("location", "/").with("set-cookie", session(&token)))
        }
        ["api", ..] | ["first", ..] => Err(Fail(404, "There is nothing here.".into())),
        _ if is_get => Ok(page::file(path)),
        _ => Err(Fail(405, "That cannot be done here.".into())),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    name: String,
    kind: String,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Allow {
    may: Option<Vec<Scope>>,
}

/// The version of a part the page showed when its update was asked for.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shown {
    version: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Agent {
    name: String,
    may: Option<Vec<Scope>>,
}

fn api(app: &App, request: &Request<Vec<u8>>, path: &[&str], caller: Option<Caller>, from: IpAddr) -> Result<Reply, Fail> {
    let method = request.method();
    let get = *method == Method::GET;
    let post = *method == Method::POST;
    let ok = |body: String| Ok(Reply::json(200, body));
    let keys = || app.keys.lock().unwrap_or_else(|e| e.into_inner());

    // What somebody who is not in yet may do: ask to be let in, and see that they are not.
    match path {
        ["pair"] if post => {
            let pair: Pair = read(request)?;
            let (id, code, until) = keys().ask(&pair.name, &pair.kind, from, now_ms()).map_err(refusal)?;
            app.publish_devices();
            return ok(json!({ "id": id, "code": code, "until": until }).to_string());
        }
        ["pair", id] if get => {
            let poll = keys().poll(id, from, now_ms()).map_err(refusal)?;
            let state = |s: &str| json!({ "state": s }).to_string();
            return Ok(match poll {
                Poll::Waiting => Reply::json(200, state("waiting")),
                Poll::Expired => Reply::json(200, state("expired")),
                Poll::Refused => Reply::json(200, state("refused")),
                // A browser keeps it where no script reads it; a TV or an agent is shown it this once.
                Poll::Allowed { token, kind } if matches!(kind.as_str(), "window" | "browser") => Reply::json(200, state("allowed")).with("set-cookie", session(&token)),
                Poll::Allowed { token, .. } => Reply::json(200, json!({ "state": "allowed", "token": token }).to_string()),
            });
        }
        ["devices"] if get => {
            let (me, admin) = caller.as_ref().map_or(("", false), |c| (c.id.as_str(), allows(&c.may, Scope::Admin)));
            return ok(to_json(&app.devices(me, admin)));
        }
        _ => {}
    }

    let caller = caller.ok_or_else(|| Fail(401, "This device is not in yet.".into()))?;
    let admin = allows(&caller.may, Scope::Admin);
    let devices = || ok(to_json(&app.devices(&caller.id, admin)));
    match path {
        ["now"] if get => {
            caller.need(Scope::Read)?;
            ok(to_json(&app.now()))
        }
        ["parts"] if get => {
            caller.need(Scope::Read)?;
            ok(to_json(&app.parts()))
        }
        ["parts", "check"] if post => {
            caller.need(Scope::Read)?;
            ok(to_json(&app.check_again()?))
        }
        ["parts", id, "update"] if post => {
            caller.need(Scope::Change)?;
            app.update(&caller.by, id, Some(&read::<Shown>(request)?.version))?;
            ok(to_json(&app.parts()))
        }
        ["parts", id, "undo"] if post => {
            caller.need(Scope::Change)?;
            app.update(&caller.by, id, None)?;
            ok(to_json(&app.parts()))
        }
        ["parts", id, action] if post => {
            caller.need(Scope::Change)?;
            app.part_action(&caller.by, id, action)?;
            ok(to_json(&app.parts()))
        }
        ["shelf"] if get => {
            caller.need(Scope::Read)?;
            ok(to_json(&app.shelf()?))
        }
        ["shelf", id, action] if post => {
            caller.need(Scope::Change)?;
            tend(app, request, &caller.by, id, action)
        }
        ["games"] if get => {
            caller.need(Scope::Read)?;
            ok(to_json(&app.games()?))
        }
        ["games", id, kind] if get => {
            caller.need(Scope::Read)?;
            let kind = match *kind {
                "portrait" => ArtKind::Portrait,
                "hero" => ArtKind::Hero,
                "logo" => ArtKind::Logo,
                _ => return Err(Fail(404, "There is no such picture.".into())),
            };
            let id = decode(id).ok_or_else(|| Fail(404, "There is no such game.".into()))?;
            let (mime, bytes) = app.art(&id, kind)?;
            Ok(Reply::new(200, mime, bytes).with("cache-control", "private, max-age=86400"))
        }
        ["changes"] if get => {
            caller.need(Scope::Read)?;
            ok(to_json(&app.changes()))
        }
        ["changes", id, "undo"] if post => {
            caller.need(Scope::Change)?;
            app.undo(&caller.by, id)?;
            ok(to_json(&app.changes()))
        }
        ["ideas"] if get => {
            caller.need(Scope::Read)?;
            ok(to_json(&app.ideas()))
        }
        ["ideas"] if post => {
            caller.need(Scope::Suggest)?;
            app.add_idea(&caller.by, read::<NewIdea>(request)?)?;
            ok(to_json(&app.ideas()))
        }
        ["ideas", id, verdict @ ("accept" | "dismiss")] if post => {
            caller.need(Scope::Change)?;
            app.decide_idea(id, if *verdict == "accept" { "accepted" } else { "dismissed" })?;
            ok(to_json(&app.ideas()))
        }
        ["devices"] if post => {
            caller.need(Scope::Admin)?;
            let agent: Agent = read(request)?;
            let (id, token) = keys().agent(&agent.name, agent.may, now_ms()).map_err(refusal)?;
            app.publish_devices();
            ok(json!({ "id": id, "token": token }).to_string())
        }
        ["devices", id, "allow"] if post => {
            caller.need(Scope::Admin)?;
            let allow: Allow = read_or_default(request)?;
            keys().allow(id, allow.may, now_ms()).map_err(refusal)?;
            app.publish_devices();
            devices()
        }
        // A device may always end itself.
        ["devices", id] if *method == Method::DELETE => {
            if *id != caller.id {
                caller.need(Scope::Admin)?;
            }
            keys().remove(id, now_ms()).map_err(refusal)?;
            app.drop_listeners(id);
            app.publish_devices();
            devices()
        }
        ["events"] if get => {
            caller.need(Scope::Read)?;
            let events = app.listen(&caller.id, admin)?;
            Ok(Reply { status: 200, headers: vec![("content-type", "text/event-stream".into())], body: Body::Events(events) })
        }
        ["mcp"] if post => Ok(mcp::handle(app, &caller, request.body())),
        ["mcp"] => Err(Fail(405, "MCP is spoken with POST here.".into())),
        _ => Err(Fail(404, "There is nothing here.".into())),
    }
}
