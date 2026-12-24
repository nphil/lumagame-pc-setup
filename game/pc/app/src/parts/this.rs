//! This program. Its releases are not published anywhere it can ask yet, so there is no newest one.

use super::{Facts, Look, Module};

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
        Some(Look::installed(env!("CARGO_PKG_VERSION")))
    }
}
