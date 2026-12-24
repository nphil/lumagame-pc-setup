//! What the API says. The samples in `web/fixtures` are the contract: names, types and which may be null.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Unix time in milliseconds.
pub type Millis = u64;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Now {
    pub at: Millis,
    pub pc: PcInfo,
    pub playing: Option<Playing>,
    pub stream: Option<Stream>,
    pub game: Option<FrameRate>,
    pub card: Option<Card>,
    pub processor: Processor,
    pub memory: Memory,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PcInfo {
    pub name: String,
    pub awake: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Playing {
    pub game: String,
    pub title: String,
    pub way: String,
    pub since: Millis,
    /// The device it is streamed to.
    pub on: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Stream {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub hdr: bool,
    pub codec: String,
    pub mbps: f64,
    pub encode_ms: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FrameRate {
    pub fps: Option<f64>,
    pub shown: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Card {
    pub name: String,
    pub busy: u32,
    pub celsius: Option<u32>,
    pub watts: Option<u32>,
    pub limit_watts: Option<u32>,
    pub memory_used_mb: u64,
    pub memory_mb: u64,
    pub mhz: u32,
    pub fan: Option<u32>,
    pub held_by: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Processor {
    pub name: String,
    pub busy: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Memory {
    pub used_mb: u64,
    pub total_mb: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Part {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub what: String,
    pub installed: Option<String>,
    pub newest: Option<String>,
    pub state: String,
    pub can: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    pub since: Option<Millis>,
    pub checked: Option<Millis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
    /// How far an update or its undo is, while one runs.
    pub progress: Option<Progress>,
    /// Why the last one did not work, until the next try.
    pub failed: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Progress {
    /// "Downloading", "Checking", "Building" or "Putting it in".
    pub step: String,
    pub percent: Option<u8>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Game {
    pub id: String,
    pub title: String,
    pub store: String,
    pub engine: Option<String>,
    pub art: Art,
    pub last_played: Option<Millis>,
    pub ways: Vec<Way>,
    pub size: Size,
    pub part: Option<String>,
    pub settings: Vec<Setting>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Art {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portrait: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Way {
    pub id: String,
    pub name: String,
    pub line: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Size {
    pub wanted: Option<[u32; 2]>,
    pub drawn: Option<[u32; 2]>,
    pub state: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Setting {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub value: Value,
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub id: String,
    pub at: Millis,
    pub what: String,
    pub detail: Option<String>,
    pub by: String,
    pub from: String,
    pub to: String,
    pub brought: Option<String>,
    pub undo: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Idea {
    pub id: String,
    pub at: Millis,
    pub by: String,
    pub title: String,
    pub text: String,
    pub gain: String,
    pub cost: String,
    pub advice: String,
    pub source: Option<String>,
    pub part: Option<String>,
    pub state: String,
    pub change: Option<IdeaChange>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct IdeaChange {
    pub game: String,
    pub recipe: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Devices {
    #[serde(rename = "in")]
    pub inside: Vec<Device>,
    pub asking: Vec<Asking>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub may: Vec<crate::auth::Scope>,
    pub since: Millis,
    pub used: Millis,
    pub me: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Asking {
    pub id: String,
    pub name: String,
    pub code: String,
    pub until: Millis,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;

    fn same<T: DeserializeOwned + Serialize>(text: &str) {
        let want: Value = serde_json::from_str(text).unwrap();
        let typed: T = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_value(&typed).unwrap(), want);
    }

    #[test]
    fn every_fixture_reads_and_writes_back_the_same() {
        same::<Now>(include_str!("../web/fixtures/now.json"));
        same::<Vec<Part>>(include_str!("../web/fixtures/parts.json"));
        same::<Vec<Game>>(include_str!("../web/fixtures/games.json"));
        same::<Vec<Change>>(include_str!("../web/fixtures/changes.json"));
        same::<Vec<Idea>>(include_str!("../web/fixtures/ideas.json"));
        same::<Devices>(include_str!("../web/fixtures/devices.json"));
    }
}
