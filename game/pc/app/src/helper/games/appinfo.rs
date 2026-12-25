//! A game's name and folder out of Steam's binary notes of every game of the account: `appcache\appinfo\appinfo_00.vdf`
//! to `_ff.vdf` since the client of December 2026, one `appcache\appinfo.vdf` before. A manifest for a game that is not
//! there yet needs both, and the TV sends only the number. Only that game's entry and the table of words are read; the
//! rest is skipped over.

use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Versions 28 (words in place) and 29 (words in a table at the end) of the one file, and 42, of which there are many.
const WORDS_IN_PLACE: u32 = 0x0756_4428;
const WORDS_IN_TABLE: u32 = 0x0756_4429;
const ONE_OF_MANY: u32 = 0x0756_442a;
/// What stands in an entry before its values: state, time, token, two hashes and a change number.
const HEAD: usize = 60;
/// One of many has all that but the last hash in its index, a row a game.
const HASH: usize = 20;
const ROW: u32 = 80;
const FILES: usize = 256;
const ENTRY: u32 = 8 << 20;
const TABLE: u64 = 32 << 20;

type Found = (Option<String>, Option<String>);

fn number(from: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    from.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn until_nul<'a>(at: &mut &'a [u8]) -> Option<&'a [u8]> {
    let end = at.iter().position(|&b| b == 0)?;
    let (word, rest) = at.split_at(end);
    *at = &rest[1..];
    Some(word)
}

fn take<'a>(at: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (taken, rest) = at.split_at_checked(count)?;
    *at = rest;
    Some(taken)
}

/// The values of one block, with `name` and `installdir` picked out of where they belong.
fn block<'a>(at: &mut &'a [u8], words: Option<&[&'a [u8]]>, path: &mut Vec<&'a [u8]>, found: &mut Found) -> Option<()> {
    loop {
        let kind = take(at, 1)?[0];
        if kind == 8 {
            return Some(());
        }
        let key = match words {
            Some(words) => *words.get(u32::from_le_bytes(take(at, 4)?.try_into().ok()?) as usize)?,
            None => until_nul(at)?,
        };
        match kind {
            0 if path.len() < 8 => {
                path.push(key);
                block(at, words, path, found)?;
                path.pop();
            }
            1 => {
                let value = String::from_utf8_lossy(until_nul(at)?);
                match (path.get(1..), key) {
                    (Some([b"common"]), b"name") => found.0 = Some(value.into_owned()),
                    (Some([b"config"]), b"installdir") => found.1 = Some(value.into_owned()),
                    _ => {}
                }
            }
            2 | 3 | 4 | 6 => _ = take(at, 4)?,
            7 | 10 => _ = take(at, 8)?,
            _ => return None,
        }
    }
}

fn split(mut words: &[u8]) -> Vec<&[u8]> {
    std::iter::from_fn(|| until_nul(&mut words)).collect()
}

/// The name and the folder of `app`; None where Steam has noted nothing of it, or in a form not known.
pub fn lookup(steam: &Path, app: u32) -> Option<Found> {
    let cache = steam.join("appcache");
    // Which of the files a game is in is not known; each says so in its first kilobytes.
    let mut many = fs::read_dir(cache.join("appinfo")).into_iter().flatten().filter_map(Result::ok).take(FILES);
    many.find_map(|file| in_one_of_many(&file.path(), app)).or_else(|| in_the_one(&cache.join("appinfo.vdf"), app))
}

fn in_one_of_many(path: &Path, app: u32) -> Option<Found> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let mut head = [0; 11];
    for each in &mut head {
        *each = number(&mut file).ok()?;
    }
    let [version, _, _, _, games, index, _, words, ..] = head;
    if version != ONE_OF_MANY || games.checked_mul(ROW) != Some(index) || index > ENTRY || u64::from(words) > TABLE {
        return None;
    }
    let mut rows = vec![0; index as usize];
    file.read_exact(&mut rows).ok()?;
    let row = rows.as_chunks::<{ ROW as usize }>().0.iter().find(|row| row[..4] == app.to_le_bytes())?;
    let (start, size) = (u32::from_le_bytes(row[4..8].try_into().ok()?), u32::from_le_bytes(row[8..12].try_into().ok()?));
    if size > ENTRY {
        return None;
    }
    let mut table = vec![0; words as usize];
    file.read_exact(&mut table).ok()?;
    file.seek_relative(start.into()).ok()?;
    let mut entry = vec![0; size as usize];
    file.read_exact(&mut entry).ok()?;
    let mut found = (None, None);
    block(&mut entry.get(HASH..)?, Some(&split(&table)), &mut Vec::new(), &mut found)?;
    Some(found)
}

fn in_the_one(path: &Path, app: u32) -> Option<Found> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let version = number(&mut file).ok()?;
    number(&mut file).ok()?;
    let table = match version {
        WORDS_IN_PLACE => None,
        WORDS_IN_TABLE => {
            let mut at = [0; 8];
            file.read_exact(&mut at).ok()?;
            Some(u64::from_le_bytes(at))
        }
        _ => return None,
    };
    let entry = loop {
        let this = number(&mut file).ok()?;
        if this == 0 {
            return None;
        }
        let size = number(&mut file).ok()?;
        if this == app {
            if size > ENTRY {
                return None;
            }
            let mut entry = vec![0; size as usize];
            file.read_exact(&mut entry).ok()?;
            break entry;
        }
        file.seek_relative(size.into()).ok()?;
    };
    let mut words = Vec::new();
    if let Some(table) = table {
        file.seek(SeekFrom::Start(table)).ok()?;
        file.take(TABLE).read_to_end(&mut words).ok()?;
    }
    let words = table.map(|_| split(words.get(4..).unwrap_or_default()));
    let mut found = (None, None);
    block(&mut entry.get(HEAD..)?, words.as_deref(), &mut Vec::new(), &mut found)?;
    Some(found)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Steam's file of version 29 with these games, each with a name and a folder.
    pub fn made_up(games: &[(u32, &str, &str)]) -> Vec<u8> {
        const WORDS: [&str; 5] = ["appinfo", "common", "name", "config", "installdir"];
        let mut entries = Vec::new();
        for &(app, name, folder) in games {
            let word = |kind: u8, index: u32| [&[kind][..], &index.to_le_bytes()].concat();
            let mut values = word(0, 0);
            values.extend(word(2, 2));
            values.extend(7u32.to_le_bytes());
            for (section, key, value) in [(1, 2, name), (3, 4, folder)] {
                values.extend(word(0, section));
                values.extend(word(1, key));
                values.extend(value.bytes().chain([0]));
                values.push(8);
            }
            values.extend([8, 8]);
            entries.extend(app.to_le_bytes());
            entries.extend(((HEAD + values.len()) as u32).to_le_bytes());
            entries.extend([0; HEAD]);
            entries.extend(values);
        }
        entries.extend(0u32.to_le_bytes());
        let mut file = [WORDS_IN_TABLE.to_le_bytes(), 1u32.to_le_bytes()].concat();
        file.extend((16 + entries.len() as u64).to_le_bytes());
        file.extend(entries);
        file.extend((WORDS.len() as u32).to_le_bytes());
        file.extend(WORDS.iter().flat_map(|w| w.bytes().chain([0])));
        file
    }

    /// One of Steam's files of version 42 with these games.
    fn one_of_many(games: &[(u32, &str, &str)]) -> Vec<u8> {
        const WORDS: &[u8] = b"appinfo\0common\0name\0config\0installdir\0";
        let (mut index, mut data) = (Vec::new(), Vec::new());
        for &(app, name, folder) in games {
            let word = |kind: u8, index: u32| [&[kind][..], &index.to_le_bytes()].concat();
            let values = |section: u32, key: u32, value: &str| [&word(0, section)[..], &word(1, key), value.as_bytes(), &[0, 8]].concat();
            let entry = [&[7; HASH][..], &word(0, 0), &values(1, 2, name), &values(3, 4, folder), &[8, 8]].concat();
            index.extend([app, data.len() as u32, entry.len() as u32].map(u32::to_le_bytes).concat());
            index.extend([0; ROW as usize - 12]);
            data.extend(entry);
        }
        let head = [ONE_OF_MANY, 1, 137, 256, games.len() as u32, index.len() as u32, 5, WORDS.len() as u32, data.len() as u32, 9, 9];
        [&head.map(u32::to_le_bytes).concat()[..], &index, WORDS, &data].concat()
    }

    #[test]
    fn a_game_is_found_in_the_one_of_steams_files_that_has_it() {
        let steam = tempfile::tempdir().unwrap();
        let many = steam.path().join("appcache").join("appinfo");
        fs::create_dir_all(&many).unwrap();
        let whole = one_of_many(&[(70, "Half-Life", "Half-Life"), (239_030, "Papers, Please", "PapersPlease")]);
        fs::write(many.join("appinfo_01.vdf"), one_of_many(&[(400, "Portal", "Portal")])).unwrap();
        fs::write(many.join("appinfo_89.vdf"), &whole).unwrap();
        fs::write(many.join("appinfo_8a.vdf"), b"").unwrap();
        assert_eq!(lookup(steam.path(), 239_030), Some((Some("Papers, Please".into()), Some("PapersPlease".into()))));
        assert_eq!(lookup(steam.path(), 7), None);
        // An older client's file is there beside them, or alone.
        fs::write(steam.path().join("appcache").join("appinfo.vdf"), made_up(&[(620, "Portal 2", "Portal 2")])).unwrap();
        assert_eq!(lookup(steam.path(), 620).unwrap().0.as_deref(), Some("Portal 2"));
        for cut in [3, 60, 200, whole.len() - 9] {
            fs::write(many.join("appinfo_89.vdf"), &whole[..cut]).unwrap();
            assert_eq!(lookup(steam.path(), 239_030), None, "cut at {cut}");
        }
    }

    #[test]
    fn the_name_and_folder_of_one_game_are_found_past_the_others() {
        let steam = tempfile::tempdir().unwrap();
        std::fs::create_dir(steam.path().join("appcache")).unwrap();
        let file = steam.path().join("appcache").join("appinfo.vdf");
        let whole = made_up(&[(400, "Portal", "Portal"), (620, "Portal 2", "Portal 2 folder")]);
        std::fs::write(&file, &whole).unwrap();
        assert_eq!(lookup(steam.path(), 620), Some((Some("Portal 2".into()), Some("Portal 2 folder".into()))));
        assert_eq!(lookup(steam.path(), 7), None);
        for cut in [3, 20, whole.len() / 2] {
            std::fs::write(&file, &whole[..cut]).unwrap();
            assert_eq!(lookup(steam.path(), 620), None, "cut at {cut}");
        }
    }
}
