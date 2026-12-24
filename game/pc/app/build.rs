//! Puts the page's build output (`web/dist`) into the program; without one, a page that says so.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist = root.join("web/dist");
    println!("cargo:rerun-if-changed=web/dist");
    let mut files = Vec::new();
    walk(&dist, &dist, &mut files);
    files.sort();
    let mut code = String::from("pub static PAGE: &[(&str, &str, &[u8])] = &[\n");
    for (route, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(code, "    ({route:?}, {:?}, include_bytes!({path:?})),", mime(route)).unwrap();
    }
    if !files.iter().any(|(route, _)| route == "/index.html") {
        code.push_str(
            "    (\"/index.html\", \"text/html; charset=utf-8\", b\"<!doctype html><meta charset=utf-8><title>LumaGame</title><p>This build has no page. Build it in game/pc/app/web and build the program again.\"),\n",
        );
    }
    code.push_str("];\n");
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("page.rs"), code).unwrap();
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push((format!("/{}", rel.to_string_lossy().replace('\\', "/")), path));
        }
    }
}

fn mime(route: &str) -> &'static str {
    match route.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}
