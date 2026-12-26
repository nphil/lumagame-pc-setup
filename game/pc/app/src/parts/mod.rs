//! What the PC app looks after. Each part is a module of its own that knows how to tell what is installed,
//! where its newest version is announced and how it is switched; a new kind of thing is a new module and a
//! line in `ALL`.

mod dark;
mod driver;
mod firmware;
mod frames;
mod longshot;
mod scaling;
mod shaders;
mod stream;
mod this;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::helper::Job;
use crate::store::Undo;
use crate::types::{Millis, Part};
use crate::versions::{self, Source};

/// What was found on the PC, for the parts to read.
#[derive(Default, Clone)]
pub struct Facts {
    pub card: Option<String>,
    pub driver: Option<String>,
    pub firmware: Option<String>,
    /// Punktfunk, when it answers.
    pub stream: Option<String>,
    pub frames: Option<Frames>,
    pub shader_store: Option<bool>,
    pub dark_desk: Option<bool>,
    /// The game started by Longshot and Longshot's version.
    pub longshot: Option<(String, String)>,
    /// Lossless Scaling's, when it makes games smooth.
    pub scaling: Option<String>,
}

#[derive(Deserialize, Default, Clone)]
pub struct Frames {
    pub on: bool,
    pub installed: Option<String>,
}

/// A part as it is on this PC.
pub struct Look {
    pub installed: Option<String>,
    pub off: bool,
    /// Only what works now.
    pub can: &'static [&'static str],
    pub game: Option<String>,
}

impl Look {
    fn installed(version: &str) -> Look {
        Look { installed: Some(version.to_string()), off: false, can: &[], game: None }
    }
}

/// Switching a part on or off: what to ask the helper, how to say it, and how to take it back.
pub struct Switch {
    pub job: Job,
    pub what: &'static str,
    pub detail: &'static str,
    pub from: &'static str,
    pub to: &'static str,
    pub back: Undo,
}

pub trait Module: Sync {
    fn id(&self) -> &'static str;
    fn kind(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn what(&self) -> &'static str;
    /// `None` when the PC has no such thing.
    fn look(&self, facts: &Facts) -> Option<Look>;
    fn source(&self, _: &Facts) -> Option<Source> {
        None
    }
    /// Whether the helper can put a newer one in (`helper/update`).
    fn updates(&self) -> bool {
        false
    }
    /// About how long an update takes, where that is worth saying.
    fn minutes(&self) -> Option<u32> {
        None
    }
    fn switch(&self, _on: bool) -> Option<Switch> {
        None
    }
}

pub static ALL: [&dyn Module; 9] = [
    &longshot::Longshot,
    &scaling::LosslessScaling,
    &frames::FrameGeneration,
    &driver::Driver,
    &stream::Streaming,
    &shaders::ShaderStore,
    &dark::DarkDesk,
    &this::ThisApp,
    &firmware::CardFirmware,
];

pub fn module(id: &str) -> Option<&'static dyn Module> {
    ALL.iter().copied().find(|m| m.id() == id)
}

/// What is remembered of a part between runs: the newest version last heard of, and since when the installed
/// one is there.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
pub struct Known {
    pub newest: Option<String>,
    pub checked: Option<Millis>,
    pub installed: Option<String>,
    pub since: Option<Millis>,
}

pub type Remembered = BTreeMap<String, Known>;

/// The list for `/parts`. Returns whether something was learnt that is worth keeping.
pub fn list(facts: &Facts, known: &mut Remembered, now: Millis) -> (Vec<Part>, bool) {
    let mut learnt = false;
    let parts = ALL
        .iter()
        .filter_map(|module| {
            let look = module.look(facts)?;
            let known = known.entry(module.id().to_string()).or_default();
            let installed = look.installed.clone().unwrap_or_else(|| "off".into());
            if known.installed.as_deref() != Some(&installed) {
                known.installed = Some(installed);
                known.since = Some(now);
                learnt = true;
            }
            let has_source = module.source(facts).is_some();
            let newest = has_source.then(|| known.newest.clone()).flatten();
            let update = !look.off && newest.as_deref().zip(look.installed.as_deref()).is_some_and(|(n, i)| versions::newer(n, i));
            Some(Part {
                id: module.id().into(),
                kind: module.kind().into(),
                name: module.name().into(),
                what: module.what().into(),
                installed: look.installed,
                newest,
                state: if look.off { "off" } else if update { "update" } else { "ok" }.into(),
                can: look.can.iter().copied().chain(module.updates().then_some("update")).map(String::from).collect(),
                minutes: module.minutes(),
                since: known.since,
                // What has no release list was looked at just now.
                checked: if has_source { known.checked } else { Some(now) },
                game: look.game,
                progress: None,
                failed: None,
            })
        })
        .collect();
    (parts, learnt)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            card: Some("NVIDIA GeForce RTX 3080".into()),
            driver: Some("621.47".into()),
            stream: Some("0.49.0".into()),
            frames: Some(Frames { on: false, installed: Some("1.8.1".into()) }),
            shader_store: Some(false),
            dark_desk: Some(true),
            longshot: Some(("custom:z".into(), "4.3.0".into())),
            scaling: Some("3.3.0".into()),
            firmware: None,
        }
    }

    #[test]
    fn a_part_that_is_not_there_is_not_listed_and_states_follow_the_versions() {
        let mut known = Remembered::new();
        known.insert("longshot".into(), Known { newest: Some("4.3.1".into()), checked: Some(5), ..Known::default() });
        let (parts, learnt) = list(&facts(), &mut known, 10);
        assert!(learnt);
        let seen: Vec<_> = parts.iter().map(|p| (p.id.as_str(), p.state.as_str(), p.can.join(","))).collect();
        assert_eq!(
            seen,
            [
                ("longshot", "update", "update".into()),
                ("scaling", "ok", String::new()),
                ("frames", "off", "on,update".into()),
                ("driver", "ok", String::new()),
                ("stream", "ok", String::new()),
                ("shader-store", "off", "on".into()),
                ("dark-desk", "ok", "off".into()),
                ("lumagame", "ok", "update".into()),
            ]
        );
        assert_eq!((parts[0].game.as_deref(), parts[0].checked, parts[0].since), (Some("custom:z"), Some(5), Some(10)));
        let (later, learnt) = list(&facts(), &mut known, 20);
        assert!(!learnt);
        assert_eq!(later[0].since, Some(10));
    }

    #[test]
    fn only_the_known_card_is_looked_up_at_nvidia() {
        let driver = module("driver").unwrap();
        assert!(driver.source(&facts()).is_some());
        assert!(driver.source(&Facts { card: Some("NVIDIA GeForce RTX 4090".into()), ..facts() }).is_none());
    }
}
