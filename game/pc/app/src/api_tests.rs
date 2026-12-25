//! Each rule of "Ways in" tried against the API, and its answers against the samples.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};

use hyper::Request;
use serde_json::{Value, json};

use crate::api::{Body, Reply, handle, handle_tv, tv_caller};
use crate::auth::Scope;
use crate::fake::Bed;
use crate::helper::{Helper, Job};
use crate::store::now_ms;

const PHONE: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 30));
const HOST: &str = "gaming-pc:47700";

fn send(bed: &Bed, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Reply {
    let mut request = Request::builder().method(method).uri(path);
    if !headers.iter().any(|(n, _)| *n == "host") {
        request = request.header("host", HOST);
    }
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    handle(&bed.app, &request.body(body.as_bytes().to_vec()).unwrap(), PHONE)
}

fn body(reply: &Reply) -> Value {
    match &reply.body {
        Body::Full(bytes) => serde_json::from_slice(bytes).unwrap_or(Value::Null),
        Body::Events(_) => Value::Null,
    }
}

fn header(reply: &Reply, name: &str) -> String {
    reply.headers.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone()).unwrap_or_default()
}

/// A token of a device that may do `may`.
fn token(bed: &Bed, may: &[Scope]) -> String {
    let (_, secret) = bed.app.keys.lock().unwrap().agent("Claude", Some(may.to_vec()), now_ms()).unwrap();
    format!("Bearer {secret}")
}

fn get(bed: &Bed, path: &str, auth: &str) -> Value {
    let reply = send(bed, "GET", path, &[("authorization", auth)], "");
    assert_eq!(reply.status, 200, "{path}");
    body(&reply)
}

#[test]
fn nothing_is_shown_to_somebody_who_is_not_in() {
    let bed = Bed::new();
    for path in ["/api/v1/now", "/api/v1/parts", "/api/v1/games", "/api/v1/changes", "/api/v1/ideas", "/api/v1/events", "/api/v1/games/steam:526870/portrait"] {
        assert_eq!(send(&bed, "GET", path, &[], "").status, 401, "{path}");
        assert_eq!(send(&bed, "GET", path, &[("authorization", "Bearer 00")], "").status, 401, "{path}");
    }
    assert_eq!(body(&send(&bed, "GET", "/api/v1/devices", &[], "")), json!({ "in": [], "asking": [] }));
    assert_eq!(send(&bed, "POST", "/api/v1/mcp", &[], "{}").status, 401);
}

#[test]
fn a_foreign_host_or_origin_is_refused() {
    let bed = Bed::new();
    let auth = token(&bed, &[Scope::Change]);
    assert_eq!(send(&bed, "GET", "/api/v1/now", &[("authorization", &auth), ("host", "evil.example")], "").status, 403);
    assert_eq!(send(&bed, "GET", "/", &[("host", "evil.example")], "").status, 403);
    for origin in ["https://evil.example", "null", "http://gaming-pc:47700"] {
        assert_eq!(send(&bed, "GET", "/api/v1/now", &[("authorization", &auth), ("origin", origin)], "").status, 403, "{origin}");
    }
    let cookie = format!("lumapc={}", auth.trim_start_matches("Bearer "));
    let off = |origin: &[(&str, &str)]| {
        let mut headers = vec![("cookie", cookie.as_str())];
        headers.extend_from_slice(origin);
        send(&bed, "POST", "/api/v1/parts/frames/off", &headers, "").status
    };
    assert_eq!(off(&[]), 403, "a cookie without an origin changes nothing");
    assert_eq!(off(&[("origin", "https://gaming-pc:47700")]), 200);
}

#[test]
fn each_scope_opens_only_its_own_doors() {
    let bed = Bed::new();
    let (reads, suggests, changes) = (token(&bed, &[Scope::Read]), token(&bed, &[Scope::Read, Scope::Suggest]), token(&bed, &[Scope::Change]));
    let refused = |auth: &str, method: &str, path: &str, body: &str| send(&bed, method, path, &[("authorization", auth)], body).status == 403;
    let idea = r#"{"title":"t","text":"x","advice":"do"}"#;
    assert!(refused(&reads, "POST", "/api/v1/ideas", idea));
    assert!(!refused(&suggests, "POST", "/api/v1/ideas", idea));
    for (method, path, body) in [
        ("POST", "/api/v1/parts/frames/off", ""),
        ("POST", "/api/v1/parts/frames/update", r#"{"version":"1.8.2"}"#),
        ("POST", "/api/v1/parts/frames/undo", ""),
        ("POST", "/api/v1/changes/c5/undo", ""),
        ("POST", "/api/v1/ideas/i1/accept", ""),
    ] {
        assert!(refused(&suggests, method, path, body), "{path}");
    }
    for (method, path, body) in [("POST", "/api/v1/devices", r#"{"name":"x"}"#), ("POST", "/api/v1/devices/p1/allow", ""), ("DELETE", "/api/v1/devices/d1", "")] {
        assert!(refused(&changes, method, path, body), "{path}");
    }
}

#[test]
fn a_device_asks_is_allowed_and_then_is_in() {
    let bed = Bed::new();
    let admin = token(&bed, &[Scope::Read, Scope::Admin]);
    let ask = body(&send(&bed, "POST", "/api/v1/pair", &[("origin", "https://gaming-pc:47700")], r#"{"name":"iPhone","kind":"browser"}"#));
    let wait = format!("/api/v1/pair/{}", ask["id"].as_str().unwrap());
    assert_eq!(body(&send(&bed, "GET", &wait, &[], "")), json!({ "state": "waiting" }));
    let devices = get(&bed, "/api/v1/devices", &admin);
    assert_eq!(devices["asking"][0]["code"], ask["code"]);
    let allow = format!("/api/v1/devices/{}/allow", devices["asking"][0]["id"].as_str().unwrap());
    assert_eq!(send(&bed, "POST", &allow, &[("authorization", &admin)], "").status, 200);

    let reply = send(&bed, "GET", &wait, &[], "");
    assert_eq!(body(&reply), json!({ "state": "allowed" }), "a browser's token is in its cookie alone");
    let set = header(&reply, "set-cookie");
    for part in ["lumapc=", "HttpOnly", "Secure", "SameSite=Strict"] {
        assert!(set.contains(part), "{set}");
    }
    let cookie = set.split(';').next().unwrap();
    assert_eq!(send(&bed, "GET", "/api/v1/now", &[("cookie", cookie)], "").status, 200);
    assert_eq!(send(&bed, "GET", &wait, &[], "").status, 404);
}

#[test]
fn the_first_window_gets_in_once_with_the_helpers_code() {
    let bed = Bed::new();
    let code = bed.app.helper.ask(&crate::helper::Job::Code {}).unwrap()["code"].as_str().unwrap().to_string();
    assert_eq!(send(&bed, "GET", "/first/0000", &[], "").status, 404);
    let reply = send(&bed, "GET", &format!("/first/{code}"), &[], "");
    assert_eq!((reply.status, header(&reply, "location").as_str()), (303, "/"));
    assert!(header(&reply, "set-cookie").contains("SameSite=Strict"));
    assert_eq!(send(&bed, "GET", &format!("/first/{code}"), &[], "").status, 404);
}

#[test]
fn every_answer_has_the_security_headers_and_none_allows_another_site() {
    let bed = Bed::new();
    for reply in [send(&bed, "GET", "/", &[], ""), send(&bed, "GET", "/api/v1/now", &[], ""), send(&bed, "OPTIONS", "/api/v1/now", &[], "")] {
        assert!(header(&reply, "content-security-policy").contains("frame-ancestors 'none'"));
        assert!(!header(&reply, "content-security-policy").contains("unsafe-inline"));
        assert_eq!(header(&reply, "x-content-type-options"), "nosniff");
        assert_eq!(header(&reply, "referrer-policy"), "no-referrer");
        assert!(reply.headers.iter().all(|(n, _)| !n.starts_with("access-control")));
    }
}

#[test]
fn a_path_outside_the_page_gets_the_page() {
    let bed = Bed::new();
    let reply = send(&bed, "GET", "/../../etc/passwd", &[], "");
    assert!(header(&reply, "content-type").starts_with("text/html"));
}

/// The names of the fields, and what is null, of an object or of each object of a list.
fn shape(value: &Value, path: &str, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => map.iter().for_each(|(name, v)| {
            let path = format!("{path}.{name}");
            out.insert(path.clone());
            shape(v, &path, out);
        }),
        Value::Array(list) => list.iter().for_each(|v| shape(v, path, out)),
        _ => {}
    }
}

#[test]
fn answers_have_the_fields_of_the_samples() {
    let bed = Bed::new();
    let auth = token(&bed, &[Scope::Read, Scope::Admin]);
    for (path, sample) in [
        ("/api/v1/now", include_str!("../web/fixtures/now.json")),
        ("/api/v1/parts", include_str!("../web/fixtures/parts.json")),
        ("/api/v1/games", include_str!("../web/fixtures/games.json")),
        ("/api/v1/changes", include_str!("../web/fixtures/changes.json")),
        ("/api/v1/ideas", include_str!("../web/fixtures/ideas.json")),
    ] {
        let (mut got, mut want) = (BTreeSet::new(), BTreeSet::new());
        shape(&get(&bed, path, &auth), "", &mut got);
        shape(&serde_json::from_str(sample).unwrap(), "", &mut want);
        // What a later phase fills in: a game's settings.
        want.retain(|p| !p.starts_with(".settings."));
        assert_eq!(got, want, "{path}");
    }
    let games = get(&bed, "/api/v1/games", &auth);
    assert_eq!((games[0]["part"].as_str(), games[0]["engine"].as_str(), games[1]["engine"].as_str()), (Some("longshot"), None, Some("Unreal")));
    let now = get(&bed, "/api/v1/now", &auth);
    assert_eq!((now["playing"]["way"].as_str(), now["game"]["shown"].as_f64()), (Some("120"), Some(118.6)));
    let art = send(&bed, "GET", games[0]["art"]["hero"].as_str().unwrap(), &[("authorization", &auth)], "");
    assert_eq!((art.status, header(&art, "content-type").as_str()), (200, "image/png"));
}

#[test]
fn a_change_is_listed_with_who_asked_and_can_be_undone() {
    let bed = Bed::new();
    let auth = token(&bed, &[Scope::Change]);
    let frames = |auth: &str| get(&bed, "/api/v1/parts", auth).as_array().unwrap().iter().find(|p| p["id"] == "frames").unwrap()["state"].clone();
    assert_eq!(send(&bed, "POST", "/api/v1/parts/frames/off", &[("authorization", &auth)], "").status, 200);
    assert_eq!(frames(&auth), "off");
    let change = get(&bed, "/api/v1/changes", &auth)[0].clone();
    assert_eq!((change["by"].as_str(), change["from"].as_str(), change["to"].as_str(), change["undo"].as_bool()), (Some("Claude"), Some("on"), Some("off"), Some(true)));

    let undo = format!("/api/v1/changes/{}/undo", change["id"].as_str().unwrap());
    assert_eq!(send(&bed, "POST", &undo, &[("authorization", &auth)], "").status, 200);
    assert_ne!(frames(&auth), "off");
    assert_eq!(send(&bed, "POST", &undo, &[("authorization", &auth)], "").status, 409);
    let changes = get(&bed, "/api/v1/changes", &auth);
    assert_eq!((changes[0]["to"].as_str(), changes[1]["undo"].as_bool()), (Some("on"), Some(false)));
}

#[test]
fn what_cannot_be_done_yet_is_a_409_with_a_sentence() {
    let bed = Bed::new();
    let auth = token(&bed, &[Scope::Change]);
    for (method, path, request) in [
        ("POST", "/api/v1/parts/driver/update", r#"{"version":"621.47"}"#),
        ("POST", "/api/v1/parts/driver/undo", ""),
        ("POST", "/api/v1/parts/driver/off", ""),
        // The sample PC is being played on.
        ("POST", "/api/v1/parts/frames/update", r#"{"version":"1.8.1"}"#),
    ] {
        let reply = send(&bed, method, path, &[("authorization", &auth)], request);
        assert_eq!(reply.status, 409, "{path}");
        assert!(body(&reply)["error"].as_str().unwrap().ends_with('.'));
    }
}

#[test]
fn mcp_lists_and_does_only_what_the_caller_may() {
    let bed = Bed::new();
    let (suggests, changes) = (token(&bed, &[Scope::Read, Scope::Suggest]), token(&bed, &[Scope::Change]));
    let rpc = |auth: &str, method: &str, params: Value| {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
        body(&send(&bed, "POST", "/api/v1/mcp", &[("authorization", auth)], &request))["result"].clone()
    };
    assert_eq!(rpc(&suggests, "initialize", json!({ "protocolVersion": "2025-03-26" }))["protocolVersion"], "2025-03-26");
    let names = |auth: &str| rpc(auth, "tools/list", json!({}))["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&suggests), ["list_parts", "list_games", "list_changes", "suggest"]);
    assert_eq!(names(&changes), ["list_parts", "list_games", "list_changes", "suggest"]);
    let idea = json!({ "name": "suggest", "arguments": { "title": "t", "text": "x", "advice": "do" } });
    assert_eq!(rpc(&token(&bed, &[Scope::Read]), "tools/call", idea.clone())["isError"], true);
    assert_eq!(rpc(&suggests, "tools/call", idea)["isError"], false);
    let idea = json!({ "name": "suggest", "arguments": { "title": "t", "text": "x", "advice": "do", "source": "file:///c:/x" } });
    assert_eq!(rpc(&suggests, "tools/call", idea)["isError"], true, "a source is a web address");
    let notified = send(&bed, "POST", "/api/v1/mcp", &[("authorization", &suggests)], r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    assert_eq!(notified.status, 202);
}

#[test]
fn events_start_with_everything_and_end_with_the_device() {
    let bed = Bed::new();
    let (_, secret) = bed.app.keys.lock().unwrap().agent("Claude", Some(vec![Scope::Read]), now_ms()).unwrap();
    let auth = format!("Bearer {secret}");
    let Body::Events(mut events) = send(&bed, "GET", "/api/v1/events", &[("authorization", &auth)], "").body else { panic!("no events") };
    let mut names = Vec::new();
    while let Ok(event) = events.try_recv() {
        let event = String::from_utf8(event.to_vec()).unwrap();
        names.push(event.lines().next().unwrap().trim_start_matches("event: ").to_string());
    }
    assert_eq!(names, ["now", "parts", "games", "changes", "ideas", "devices"]);
    assert_eq!(bed.app.listeners(), 1);
    let me = get(&bed, "/api/v1/devices", &auth)["in"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(send(&bed, "DELETE", &format!("/api/v1/devices/{me}"), &[("authorization", &auth)], "").status, 200);
    assert_eq!(bed.app.listeners(), 0);
    assert_eq!(send(&bed, "GET", "/api/v1/now", &[("authorization", &auth)], "").status, 401);
}

/// A paired TV's PC with frame generation one version behind and the one before still kept; it notes what it is
/// asked to put in.
#[derive(Clone, Default)]
struct ToolsHelper(Arc<Mutex<Vec<String>>>);

impl Helper for ToolsHelper {
    fn ask(&self, job: &Job) -> Result<Value, String> {
        let mut asked = self.0.lock().unwrap();
        match job {
            Job::Paired {} => Ok(json!(["the-tv"])),
            Job::Shelf {} => Ok(json!({})),
            Job::Frames { on: None } => Ok(json!({ "on": true, "installed": "1.8.0" })),
            Job::ShaderStore { on: None } => Ok(json!({ "on": false })),
            Job::Updates {} => {
                let running = asked.last().map(|_| json!({ "part": "frames", "progress": { "step": "Downloading", "percent": 41 }, "undo": false }));
                let kept = json!({ "frames": { "version": "1.7.0", "instead_of": "1.8.0" }, "lumagame": { "version": "0.0.1", "instead_of": "0.0.2" } });
                Ok(json!({ "running": running, "failed": {}, "finished": [], "kept": kept }))
            }
            Job::Update { part, version, by } => {
                asked.push(format!("update {part} {version} for {by}"));
                Ok(Value::Null)
            }
            Job::UndoUpdate { part, by } => {
                asked.push(format!("undo {part} for {by}"));
                Ok(Value::Null)
            }
            _ => Err("The helper does not answer.".into()),
        }
    }
}

fn on_the_tvs_port(bed: &Bed, method: &str, path: &str, auth: Option<&str>, body_text: &str) -> Reply {
    let mut request = Request::builder().method(method).uri(path).header("host", HOST);
    if let Some(auth) = auth {
        request = request.header("authorization", auth);
    }
    let request = request.body(body_text.as_bytes().to_vec()).unwrap();
    handle_tv(&bed.app, &request, tv_caller(&bed.app, &request, "the-tv"))
}

#[test]
fn the_tv_is_told_the_tools_and_puts_in_or_takes_back_what_they_offer() {
    let helper = ToolsHelper::default();
    let bed = Bed::with_helper(Box::new(helper.clone()));
    assert!(bed.app.check_newest(true));
    // As the watcher does: the versions kept come with how updates stand.
    assert!(!bed.app.follow_updates().unwrap());
    let shelf = body(&on_the_tvs_port(&bed, "GET", "/api/v1/shelf", None, ""));
    let tools = shelf["tools"].as_array().unwrap();
    let tool = |id: &str| tools.iter().find(|t| t["id"] == id).unwrap_or_else(|| panic!("{id}: {shelf}"));
    assert_eq!(tools[0]["id"], "tool:frames", "what has something newer comes first");
    assert_eq!(tools[0]["version"], "1.8.0");
    assert_eq!(tools[0]["newer"]["version"], "1.8.1");
    assert_eq!(tools[0]["before"], "1.7.0");
    assert_eq!(tools[0]["can"], json!(["update", "undo"]));
    assert_eq!(tool("tool:driver")["can"], json!([]), "nothing newer: nothing to put in");
    assert_eq!(tool("tool:shader-store")["version"], "Off");
    let own = tool("tool:lumagame");
    assert!(own["before"].is_null() && own["can"] == json!([]), "the setup has put in another one since: {own}");

    let read_only = token(&bed, &[Scope::Read]);
    let update = "/api/v1/shelf/tool%3Aframes/update";
    assert_eq!(on_the_tvs_port(&bed, "POST", update, Some(&read_only), r#"{"seen":"1.8.1"}"#).status, 403);
    assert_eq!(send(&bed, "POST", update, &[("authorization", &read_only)], r#"{"seen":"1.8.1"}"#).status, 403);
    assert_eq!(on_the_tvs_port(&bed, "POST", update, None, "").status, 409, "no version was named");
    assert_eq!(on_the_tvs_port(&bed, "POST", "/api/v1/shelf/tool%3Alongshot/undo", None, "").status, 404, "Zelda is a game");
    assert!(helper.0.lock().unwrap().is_empty());

    let reply = on_the_tvs_port(&bed, "POST", update, None, r#"{"seen":"1.8.1"}"#);
    assert_eq!(reply.status, 202);
    let under_way = body(&reply)["tools"][0].clone();
    assert_eq!(under_way["job"]["percent"], 41);
    assert_eq!(under_way["can"], json!([]), "nothing else while it runs");
    assert_eq!(on_the_tvs_port(&bed, "POST", "/api/v1/shelf/tool%3Aframes/undo", None, "").status, 202);
    assert_eq!(*helper.0.lock().unwrap(), ["update frames 1.8.1 for TV", "undo frames for TV"]);
}
