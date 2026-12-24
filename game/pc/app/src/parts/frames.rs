//! Frame generation: the unlocker `play.exe` puts beside each game (game/pc/frames.cs).

use super::{Facts, Look, Module, Switch};
use crate::helper::Job;
use crate::helper::update::frames::LIST;
use crate::store::Undo;
use crate::versions::Source;

pub struct FrameGeneration;

impl Module for FrameGeneration {
    fn id(&self) -> &'static str {
        "frames"
    }
    fn kind(&self) -> &'static str {
        "tool"
    }
    fn name(&self) -> &'static str {
        "Frame generation"
    }
    fn what(&self) -> &'static str {
        "Nvidia's own, for Zelda and games that bring it"
    }
    fn look(&self, facts: &Facts) -> Option<Look> {
        let frames = facts.frames.as_ref()?;
        let installed = frames.installed.clone()?;
        Some(Look { installed: Some(installed), off: !frames.on, can: if frames.on { &["off"] } else { &["on"] }, game: None })
    }
    fn source(&self, _: &Facts) -> Option<Source> {
        Some(Source { url: LIST, pick: |v| v["tag_name"].as_str() })
    }
    fn updates(&self) -> bool {
        true
    }
    fn switch(&self, on: bool) -> Option<Switch> {
        let (from, to) = if on { ("off", "on") } else { ("on", "off") };
        Some(Switch {
            job: Job::Frames { on: Some(on) },
            what: "Frame generation",
            detail: "The card makes every second picture itself",
            from,
            to,
            back: Undo::Frames { on: !on },
        })
    }
}
