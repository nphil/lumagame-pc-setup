//! How much Nvidia's driver keeps of the graphics programs games prepared (profile setting 0x00ac8497, set
//! for all programs). Too little and a game prepares them again at every start.

use super::{Facts, Look, Module, Switch};
use crate::helper::Job;
use crate::store::Undo;

pub struct ShaderStore;

const OWN_LIMIT: &str = "the driver's own limit";
const KEPT: &str = "16 GB";

impl Module for ShaderStore {
    fn id(&self) -> &'static str {
        "shader-store"
    }
    fn kind(&self) -> &'static str {
        "setting"
    }
    fn name(&self) -> &'static str {
        "Graphics kept ready"
    }
    fn what(&self) -> &'static str {
        "Games load in seconds instead of minutes"
    }
    fn look(&self, facts: &Facts) -> Option<Look> {
        let on = facts.shader_store?;
        Some(Look { installed: on.then(|| KEPT.to_string()), off: !on, can: if on { &["off"] } else { &["on"] }, game: None })
    }
    fn switch(&self, on: bool) -> Option<Switch> {
        let (from, to, detail) = if on {
            (OWN_LIMIT, KEPT, "The driver keeps 16 GB of what games prepared")
        } else {
            (KEPT, OWN_LIMIT, "The driver decides how much it keeps of what games prepared")
        };
        Some(Switch { job: Job::ShaderStore { on: Some(on) }, what: "Graphics kept ready", detail, from, to, back: Undo::ShaderStore { on: !on } })
    }
}
