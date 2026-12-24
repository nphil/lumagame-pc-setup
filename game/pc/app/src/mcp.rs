//! The same for agents, as MCP over streamable HTTP with plain JSON answers. A tool is listed only for a
//! caller that may use it.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{Caller, Reply};
use crate::app::{App, Fail, NewIdea};
use crate::auth::{Scope, allows};

const PROTOCOL: &str = "2025-06-18";

#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

fn tools() -> [(Scope, &'static str, &'static str, Value); 5] {
    let none = json!({ "type": "object", "properties": {}, "additionalProperties": false });
    let text = json!({ "type": "string" });
    [
        (Scope::Read, "list_parts", "What is installed on the gaming PC, with its newest version.", none.clone()),
        (Scope::Read, "list_games", "The games, the ways each can be played and the size it was drawn at.", none.clone()),
        (Scope::Read, "list_changes", "Everything that was changed, by whom and whether it can be undone.", none),
        (
            Scope::Suggest,
            "suggest",
            "Write an idea for the owner. Nothing changes by it.",
            json!({
                "type": "object",
                "properties": {
                    "title": text, "text": text,
                    "gain": { "type": "string", "description": "What it brings" },
                    "cost": { "type": "string", "description": "What it costs" },
                    "advice": { "type": "string", "enum": ["do", "wait"] },
                    "source": { "type": "string", "description": "https address it comes from" },
                    "part": { "type": "string", "description": "id from list_parts" },
                    "change": { "type": "object", "properties": { "game": text, "recipe": { "type": "boolean" } }, "required": ["game", "recipe"] }
                },
                "required": ["title", "text", "advice"],
                "additionalProperties": false
            }),
        ),
        (
            Scope::Change,
            "set_way",
            "Choose how a game is started when nothing else is asked for.",
            json!({
                "type": "object",
                "properties": { "game": text, "way": { "type": "string", "description": "a way id from list_games; empty for the usual one" } },
                "required": ["game", "way"],
                "additionalProperties": false
            }),
        ),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetWay {
    game: String,
    way: String,
}

fn call(app: &App, caller: &Caller, name: &str, arguments: Value) -> Result<Value, Fail> {
    let scope = tools().into_iter().find(|t| t.1 == name).ok_or_else(|| Fail(404, "There is no such tool.".into()))?.0;
    caller.need(scope)?;
    let wrong = |_| Fail(400, "The arguments do not fit the tool.".into());
    let value = |v: Result<Value, serde_json::Error>| v.map_err(|_| Fail(500, "The answer could not be written.".into()));
    match name {
        "list_parts" => value(serde_json::to_value(app.parts())),
        "list_games" => value(serde_json::to_value(app.games()?)),
        "list_changes" => value(serde_json::to_value(app.changes())),
        "suggest" => {
            app.add_idea(&caller.by, serde_json::from_value::<NewIdea>(arguments).map_err(wrong)?)?;
            value(serde_json::to_value(app.ideas().last()))
        }
        _ => {
            let set: SetWay = serde_json::from_value(arguments).map_err(wrong)?;
            app.set_way(&caller.by, &set.game, &set.way)?;
            Ok(json!({ "game": set.game, "way": set.way }))
        }
    }
}

pub fn handle(app: &App, caller: &Caller, body: &[u8]) -> Reply {
    let answer = |status: u16, body: Value| Reply::new(status, "application/json", body.to_string());
    let error = |id: &Value, code: i64, message: &str| answer(200, json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }));
    let Ok(value) = serde_json::from_slice::<Value>(body) else { return error(&Value::Null, -32700, "Not JSON.") };
    let Ok(message) = Message::deserialize(value) else { return error(&Value::Null, -32600, "Not a request.") };
    // A notification wants no answer.
    let Some(id) = message.id else { return Reply::new(202, "application/json", "") };
    let result = match message.method.as_str() {
        "initialize" => json!({
            "protocolVersion": message.params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "lumagame-pc", "version": env!("CARGO_PKG_VERSION") },
        }),
        "ping" => json!({}),
        "tools/list" => {
            let list: Vec<Value> = tools()
                .into_iter()
                .filter(|t| allows(&caller.may, t.0))
                .map(|(_, name, description, schema)| json!({ "name": name, "description": description, "inputSchema": schema }))
                .collect();
            json!({ "tools": list })
        }
        "tools/call" => {
            let name = message.params["name"].as_str().unwrap_or("");
            let arguments = message.params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (text, failed) = match call(app, caller, name, arguments) {
                Ok(value) => (value.to_string(), false),
                Err(Fail(_, why)) => (why, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => return error(&id, -32601, "No such method."),
    };
    answer(200, json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}
