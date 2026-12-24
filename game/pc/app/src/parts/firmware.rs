//! The graphics card's own firmware. Nobody publishes a list of it, so there is no newest one.

use super::{Facts, Look, Module};

pub struct CardFirmware;

impl Module for CardFirmware {
    fn id(&self) -> &'static str {
        "card-firmware"
    }
    fn kind(&self) -> &'static str {
        "firmware"
    }
    fn name(&self) -> &'static str {
        "Card firmware"
    }
    fn what(&self) -> &'static str {
        "Opens the card's whole memory to the processor"
    }
    fn look(&self, facts: &Facts) -> Option<Look> {
        facts.firmware.as_deref().map(Look::installed)
    }
}
