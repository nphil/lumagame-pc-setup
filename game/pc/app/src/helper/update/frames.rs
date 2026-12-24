//! Frame generation's library, from MFG Unlocker's releases. `play.exe` hands the new one to each game at that
//! game's next end (game/pc/frames.cs).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{Done, Offer, Run, Updatable, json, stated, tag};
use crate::helper::{LIBRARY, System};

pub const LIST: &str = "https://api.github.com/repos/dashdogy/MFG-Unlocker/releases/latest";

pub struct Frames;

/// The library where it is now: in use, or set aside while frame generation is off.
fn found(system: &dyn System) -> Option<PathBuf> {
    ["frames", "frames.off"].iter().map(|folder| system.games_folder().join(folder).join(LIBRARY)).find(|at| at.is_file())
}

/// Puts a copy of `from` in the place of `at` in one move.
fn replace(from: &Path, at: &Path) -> io::Result<()> {
    let beside = at.with_extension("new");
    let done = fs::copy(from, &beside).and_then(|_| fs::rename(&beside, at));
    if done.is_err() {
        let _ = fs::remove_file(&beside);
    }
    done
}

impl Updatable for Frames {
    fn offer(&self, system: &dyn System) -> Result<Offer, String> {
        let list = json(system, LIST)?;
        let (tag, version) = tag(&list["tag_name"])?;
        let name = format!("MFGUnlocker-{tag}.zip");
        let file = list["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"] == name.as_str())).ok_or("The maker's release has no download.")?;
        let (size, sha256) = stated(&file["size"], file["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")))?;
        let url = format!("https://github.com/dashdogy/MFG-Unlocker/releases/download/{tag}/{name}");
        Ok(Offer { version: version.to_string(), url, size, sha256, record: serde_json::Value::Null })
    }

    fn installed(&self, run: &Run) -> Result<String, String> {
        let library = found(&*run.system).ok_or("Frame generation is not installed on this PC yet.")?;
        run.system.file_version(&library).ok_or_else(|| "The version of frame generation in use cannot be read.".into())
    }

    fn put(&self, run: &Run, _: &Offer, download: &Path) -> Result<Done, String> {
        let folder = run.folder();
        run.system.unzip(download, LIBRARY, &folder)?;
        let new = folder.join(LIBRARY);
        if !new.is_file() {
            return Err("The download has no library in it.".into());
        }
        let cannot = |e: io::Error| format!("The new library could not be put in: {e}.");
        let kept = run.keep("frames")?.join(LIBRARY);
        run.step("Putting it in", None);
        let _held = run.hold();
        run.unplayed()?;
        let there = found(&*run.system).ok_or("Frame generation is not installed any more.")?;
        let old = folder.join("old.dll");
        fs::copy(&there, &old).map_err(cannot)?;
        replace(&new, &there).map_err(cannot)?;
        fs::rename(&old, &kept).map_err(cannot)?;
        Ok(Done::Finished(Some(kept)))
    }

    fn back(&self, run: &Run, kept: &Path) -> Result<Done, String> {
        let _held = run.hold();
        run.unplayed()?;
        let there = found(&*run.system).ok_or("Frame generation is not installed any more.")?;
        replace(kept, &there).map_err(|e| format!("The library before could not be put back: {e}."))?;
        let _ = fs::remove_file(kept);
        Ok(Done::Finished(None))
    }
}
