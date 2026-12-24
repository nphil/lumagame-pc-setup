//! This program.

use super::{Facts, Look, Module};
use crate::helper::update::lumagame::LIST;
use crate::versions::Source;

pub struct ThisApp;

impl Module for ThisApp {
    fn id(&self) -> &'static str {
        "lumagame"
    }
    fn kind(&self) -> &'static str {
        "tool"
    }
    fn name(&self) -> &'static str {
        "LumaGame on the PC"
    }
    fn what(&self) -> &'static str {
        "This app and what starts the games"
    }
    fn look(&self, _: &Facts) -> Option<Look> {
        Some(Look::installed(crate::VERSION))
    }
    fn source(&self, _: &Facts) -> Option<Source> {
        Some(Source { url: LIST, pick: |v| v["version"].as_str() })
    }
    fn updates(&self) -> bool {
        true
    }
}
