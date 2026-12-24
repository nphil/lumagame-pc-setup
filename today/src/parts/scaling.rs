//! Lossless Scaling, which makes the pictures between a game's own for the way "Smooth" (game/pc/smooth.cs). It is the owner's
//! from Steam, and Steam keeps it up to date.

use super::{Facts, Look, Module};

pub struct LosslessScaling;

impl Module for LosslessScaling {
    fn id(&self) -> &'static str {
        "scaling"
    }
    fn kind(&self) -> &'static str {
        "tool"
    }
    fn name(&self) -> &'static str {
        "Lossless Scaling"
    }
    fn what(&self) -> &'static str {
        "Makes any game smooth"
    }
    fn look(&self, facts: &Facts) -> Option<Look> {
        facts.scaling.as_deref().map(Look::installed)
    }
}
