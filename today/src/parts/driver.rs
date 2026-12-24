//! Nvidia's graphics driver.

use super::{Facts, Look, Module};
use crate::versions::Source;

pub struct Driver;

/// Nvidia's lookup takes its own numbers for a card: these are the RTX 3080 (psid 120, pfid 929) on Windows 11
/// (osID 135), Game Ready, DCH. Another card gets no lookup rather than a wrong one.
const CARD: &str = "NVIDIA GeForce RTX 3080";
const LOOKUP: &str = "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid=120&pfid=929&osID=135&languageCode=1033&isWHQL=1&dch=1&sort1=0&numberOfResults=1";

impl Module for Driver {
    fn id(&self) -> &'static str {
        "driver"
    }
    fn kind(&self) -> &'static str {
        "driver"
    }
    fn name(&self) -> &'static str {
        "Nvidia driver"
    }
    fn what(&self) -> &'static str {
        "For the graphics card"
    }
    fn look(&self, facts: &Facts) -> Option<Look> {
        facts.driver.as_deref().map(Look::installed)
    }
    fn source(&self, facts: &Facts) -> Option<Source> {
        (facts.card.as_deref() == Some(CARD)).then_some(Source { url: LOOKUP, pick: |v| v["IDS"][0]["downloadInfo"]["Version"].as_str() })
    }
}
