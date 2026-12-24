//! Longshot, the recompiled game, as far as the library starts a game with it (game/pc/games/known.ts).

use super::{Facts, Look, Module};
use crate::versions::Source;

pub struct Longshot;

impl Module for Longshot {
    fn id(&self) -> &'static str {
        "longshot"
    }
    fn kind(&self) -> &'static str {
        "game"
    }
    fn name(&self) -> &'static str {
        "Zelda"
    }
    fn what(&self) -> &'static str {
        "Longshot, the recompiled Ocarina of Time"
    }
    fn look(&self, facts: &Facts) -> Option<Look> {
        let (game, version) = facts.longshot.as_ref()?;
        Some(Look { game: Some(game.clone()), ..Look::installed(version.trim_start_matches('v')) })
    }
    fn source(&self, _: &Facts) -> Option<Source> {
        Some(Source { url: "https://git.magicbean.dev/api/v1/repos/MagicBeanDev/Longshot/releases/latest", pick: |v| v["tag_name"].as_str() })
    }
}
