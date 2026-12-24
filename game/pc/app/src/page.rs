//! The page, built into the program. Only the files of the build are served; any other address is the page
//! itself, which reads the address.

use crate::api::Reply;

include!(concat!(env!("OUT_DIR"), "/page.rs"));

pub fn file(path: &str) -> Reply {
    let found = |route: &str| PAGE.iter().find(|(r, _, _)| *r == route);
    match found(path).or_else(|| found("/index.html")) {
        Some((_, kind, bytes)) => {
            let mut reply = Reply::new(200, kind, *bytes);
            reply.headers.push(("cache-control", "no-cache".into()));
            reply
        }
        None => Reply::error(404, "There is nothing here."),
    }
}
