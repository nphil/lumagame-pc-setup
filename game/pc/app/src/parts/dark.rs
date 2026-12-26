//! Whether the PC's monitors and lights go dark while only the TV is used (game/pc/dark.cs, which `rest.exe`
//! runs).

use super::{Facts, Look, Module, Switch};
use crate::helper::Job;
use crate::store::Undo;

pub struct DarkDesk;

const NAME: &str = "Dark desk while streaming";

impl Module for DarkDesk {
    fn id(&self) -> &'static str {
        "dark-desk"
    }
    fn kind(&self) -> &'static str {
        "setting"
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn what(&self) -> &'static str {
        "Monitors down and lights off while nobody is at the desk"
    }
    fn look(&self, facts: &Facts) -> Option<Look> {
        let on = facts.dark_desk?;
        Some(Look { installed: on.then(|| "On".to_string()), off: !on, can: if on { &["off"] } else { &["on"] }, game: None })
    }
    fn switch(&self, on: bool) -> Option<Switch> {
        let (from, to, detail) = if on {
            ("Off", "On", "The monitors go down and the lights go out while the TV plays and nobody is at the desk")
        } else {
            ("On", "Off", "The monitors and lights stay as they are while the TV plays")
        };
        Some(Switch { job: Job::DarkDesk { on: Some(on) }, what: NAME, detail, from, to, back: Undo::DarkDesk { on: !on } })
    }
}
