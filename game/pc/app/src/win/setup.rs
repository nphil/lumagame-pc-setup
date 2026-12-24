//! What is asked of `lumapc` on the PC: a name more for the page, and the first window's code. Putting the app in,
//! updating it and taking it away are setup.ps1's (game/pc): this program never registers, copies or starts itself.

use super::pipe::{self, OWNER_PIPE};
use super::sys;
use super::system::games_folder;
use crate::app::add_names;
use crate::helper::Job;
use crate::http::PORT;

pub fn names(names: &[String]) -> Result<(), String> {
    if !sys::is_admin() {
        return Err("This needs an administrator.".into());
    }
    add_names(&games_folder().join("pc").join("settings.json"), names)?;
    println!("Kept. It counts from the next start: Restart-Service LumaGamePC");
    Ok(())
}

/// Prints the one-time address for the first window.
pub fn code(computer: &str) -> Result<(), String> {
    let answer = pipe::ask(OWNER_PIPE, &Job::Code {})?;
    let code = answer["code"].as_str().ok_or("The helper's answer has no code.")?;
    println!("Open within two minutes, once: https://localhost:{PORT}/first/{code}");
    println!("From another computer at home:  https://{computer}:{PORT}/first/{code}");
    Ok(())
}
