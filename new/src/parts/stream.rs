//! Punktfunk, which streams the games to the TV.

use super::{Facts, Look, Module};
use crate::versions::Source;

pub struct Streaming;

impl Module for Streaming {
    fn id(&self) -> &'static str {
        "stream"
    }
    fn kind(&self) -> &'static str {
        "tool"
    }
    fn name(&self) -> &'static str {
        "Streaming to the TV"
    }
    fn what(&self) -> &'static str {
        "Punktfunk"
    }
    fn look(&self, facts: &Facts) -> Option<Look> {
        facts.stream.as_deref().map(Look::installed)
    }
    fn source(&self, _: &Facts) -> Option<Source> {
        Some(Source { url: "https://git.unom.io/api/v1/repos/unom/punktfunk/releases/latest", pick: |v| v["tag_name"].as_str() })
    }
}
