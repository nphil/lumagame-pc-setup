//! This program. It cannot replace itself while it runs: setup.ps1's `swap.ps1` puts the new one, `update\next.exe`,
//! in its place, and a copy of the one in use, `update\now.exe`, back when the new one does not come up and stay up.
//! What the script leaves there, `done` or `back`, is how the run ended; `back` may say why.

use std::fs;
use std::path::{Path, PathBuf};

use super::{Done, Offer, Run, Updatable, json, stated, tag};
use crate::helper::System;
use crate::types::Millis;

/// What the forge's `pc-app.yml` publishes; the program lies beside it.
pub const LIST: &str = "https://forge.invalid/x/luma-downloads/raw/branch/main/pc-app/lumapc.json";
/// Longer than the replacing, the minute the new one has to stay and putting the old one back take.
const GIVEN_UP: Millis = 8 * 60_000;

pub struct LumaGame;

fn cannot(e: std::io::Error) -> String {
    format!("The new version could not be put in: {e}.")
}

/// Starts the replacement with `next`, a copy of the one wanted.
fn replace(run: &Run, next: impl FnOnce(&Path) -> std::io::Result<()>) -> Result<Done, String> {
    let folder = run.folder();
    fs::create_dir_all(&folder).map_err(cannot)?;
    let now = folder.join("now.exe");
    fs::copy(run.system.program().map_err(cannot)?, &now).map_err(cannot)?;
    next(&folder.join("next.exe")).map_err(cannot)?;
    // What an earlier replacement said.
    for word in ["done", "back"] {
        let _ = fs::remove_file(folder.join(word));
    }
    run.step("Putting it in", None);
    run.unplayed()?;
    run.system.replace(&now)?;
    Ok(Done::Later)
}

/// How the replacement ended, once it has: where the version before is kept now.
pub(super) fn settle(run: &Run, wanted: &str, undo: bool, since: Millis) -> Option<Result<Option<PathBuf>, String>> {
    let folder = run.folder();
    let back = fs::read_to_string(folder.join("back")).ok();
    let done = folder.join("done").exists();
    // Without a word from the replacement, such as after a power cut, the version that runs says it.
    if back.is_none() && !done && run.system.now().saturating_sub(since) < GIVEN_UP {
        return None;
    }
    if back.is_some() || (!done && run.system.version() != wanted) {
        let why = back.filter(|why| !why.is_empty()).unwrap_or_else(|| "The new version did not start, so the one before stays.".into());
        return Some(Err(why));
    }
    Some(if undo {
        Ok(None)
    } else {
        run.keep("lumagame").map(|keep| {
            let kept = keep.join("lumapc.exe");
            fs::copy(folder.join("now.exe"), &kept).ok().map(|_| kept)
        })
    })
}

impl Updatable for LumaGame {
    fn offer(&self, system: &dyn System) -> Result<Offer, String> {
        let list = json(system, LIST)?;
        let (_, version) = tag(&list["version"])?;
        let (size, sha256) = stated(&list["size"], list["sha256"].as_str())?;
        let url = LIST.rsplit_once('/').map_or_else(String::new, |(folder, _)| format!("{folder}/lumapc.exe"));
        Ok(Offer { version: version.to_string(), url, size, sha256, record: serde_json::Value::Null })
    }

    fn installed(&self, run: &Run) -> Result<String, String> {
        Ok(run.system.version())
    }

    fn put(&self, run: &Run, _: &Offer, download: &Path) -> Result<Done, String> {
        replace(run, |next| fs::rename(download, next))
    }

    fn back(&self, run: &Run, kept: &Path) -> Result<Done, String> {
        replace(run, |next| fs::copy(kept, next).map(drop))
    }
}
