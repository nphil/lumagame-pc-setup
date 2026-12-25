//! What this PC keeps on its drives, as `GET /api/v1/shelf` says it: the TV's contract, the same as
//! `game/crates/lumagame-core/src/manage.rs`, which this program does not build against.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub drives: Vec<Drive>,
    pub games: Vec<Kept>,
    /// Whether a game of the owner's Steam account that is not here can be fetched.
    pub fetches: bool,
    /// Why nothing can be changed at the moment, in one sentence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<String>,
}

/// The shelf as it is told: what is on the drives, and the tools. The helper knows only the drives' part; the
/// tools are what the program knows of its own parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Told {
    #[serde(flatten)]
    pub shelf: Shelf,
    pub tools: Vec<Tool>,
}

/// A tool of the PC: what the games are played with, apart from the games.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub what: String,
    /// "Off" for a tool that is switched off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer: Option<Newer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    /// Update and Undo alone. A newer version without Update is put in at the PC.
    pub can: Vec<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<Job>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Drive {
    pub id: String,
    pub name: String,
    pub free: u64,
    pub size: u64,
    /// Games can be put there.
    pub takes: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer: Option<Newer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    pub can: Vec<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<Job>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Newer {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub action: Action,
    pub step: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Install,
    #[default]
    Update,
    Undo,
    Check,
    Remove,
    Stop,
}

impl Action {
    pub fn word(word: &str) -> Option<Action> {
        serde_json::from_value(serde_json::Value::String(word.into())).ok()
    }
}
