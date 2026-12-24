//! Puts the page's build output (`web/dist`) into the program; without one, a page that says so. A build for
//! Windows also gets what the file says about itself: version information, the manifest and the icon.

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
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out.join("page.rs"), code).unwrap();

    println!("cargo:rerun-if-env-changed=LUMAPC_VERSION");
    println!("cargo:rerun-if-changed=lumagame.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = env::var("LUMAPC_VERSION").unwrap_or_else(|_| env::var("CARGO_PKG_VERSION").unwrap());
        let resources = out.join("lumapc.res");
        fs::write(&resources, compiled_resources(&version, &fs::read(root.join("lumagame.ico")).unwrap())).unwrap();
        // Both of Windows' linkers take a compiled resource file as it is, so no resource compiler is needed.
        println!("cargo:rustc-link-arg-bins={}", resources.display());
    }
}

/// A `.res` file: what `rc.exe` would make of the three.
fn compiled_resources(version: &str, ico: &[u8]) -> Vec<u8> {
    const ICON: u16 = 3;
    const ICON_GROUP: u16 = 14;
    const VERSION: u16 = 16;
    const MANIFEST: u16 = 24;
    // The empty entry such a file begins with.
    let mut res = vec![0, 0, 0, 0, 32, 0, 0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff, 0, 0];
    res.resize(32, 0);

    // An `.ico` is a list of pictures with their places; the resource names each by a number instead.
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..6].to_vec();
    for (id, image) in (1..=count).zip(ico[6..].as_chunks::<16>().0) {
        let number = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap()) as usize;
        entry(&mut res, ICON, id, &ico[number(12)..number(12) + number(8)]);
        group.extend_from_slice(&image[..12]);
        group.extend(id.to_le_bytes());
    }
    entry(&mut res, ICON_GROUP, 1, &group);

    let mut numbers = version.split('.').map(|n| n.parse::<u16>().expect("a version is numbers"));
    let [a, b, c, d]: [u16; 4] = std::array::from_fn(|_| numbers.next().unwrap_or(0));
    let (high, low) = (u32::from(a) << 16 | u32::from(b), u32::from(c) << 16 | u32::from(d));
    // VS_FIXEDFILEINFO: its mark, its own version, file and product version, flags, "made for Windows NT", "a program".
    let fixed: Vec<u8> = [0xfeef04bd, 0x0001_0000, high, low, high, low, 0x3f, 0, 0x0004_0004, 1, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    let strings = [
        ("CompanyName", "nphil"),
        ("FileDescription", "LumaGame on the PC"),
        ("FileVersion", version),
        ("InternalName", "lumapc"),
        ("LegalCopyright", "Copyright (c) 2026 nphil. MIT license."),
        ("OriginalFilename", "lumapc.exe"),
        ("ProductName", "LumaGame on the PC"),
        ("ProductVersion", version),
    ]
    .map(|(name, value)| node(name, true, &utf16(value), &[]));
    // US English, Unicode: the one language the strings are in.
    let translation = node("Translation", false, &[0x09, 0x04, 0xb0, 0x04], &[]);
    let info = node(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[node("StringFileInfo", true, &[], &[node("040904b0", true, &[], &strings)]), node("VarFileInfo", true, &[], &[translation])],
    );
    entry(&mut res, VERSION, 1, &info);

    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="nphil.LumaGame.PC" version="{a}.{b}.{c}.{d}"/>
  <description>LumaGame on the PC</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings><longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware></windowsSettings>
  </application>
</assembly>
"#
    );
    entry(&mut res, MANIFEST, 1, manifest.as_bytes());
    res
}

/// One resource: its header of 32 bytes, its data, up to the next four.
fn entry(res: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    for number in [0xffff, kind, 0xffff, name] {
        res.extend(number.to_le_bytes());
    }
    res.extend(0u32.to_le_bytes());
    // Movable, pure and discardable, in US English; then a version and characteristics nothing reads.
    res.extend(0x1030u16.to_le_bytes());
    res.extend(0x0409u16.to_le_bytes());
    res.extend([0; 8]);
    res.extend_from_slice(data);
    align(res);
}

/// One node of the version information: its lengths and kind, its name, its value and what is below it.
fn node(name: &str, text: bool, value: &[u8], below: &[Vec<u8>]) -> Vec<u8> {
    let mut node = vec![0; 6];
    node.extend(utf16(name));
    align(&mut node);
    node.extend_from_slice(value);
    for child in below {
        align(&mut node);
        node.extend_from_slice(child);
    }
    // A text's length is counted in characters, anything else's in bytes.
    let value = if text { value.len() / 2 } else { value.len() };
    let head = [node.len() as u16, value as u16, u16::from(text)];
    node[..6].copy_from_slice(&head.map(u16::to_le_bytes).concat());
    node
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn align(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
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
