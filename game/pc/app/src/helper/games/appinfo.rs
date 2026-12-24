//! A game's name and folder out of `appcache\appinfo.vdf`, Steam's binary note of every game of the account.
//! A manifest for a game that is not there yet needs both, and the TV sends only the number. Only that game's
//! entry and the table of words are read; the rest is skipped over.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Versions 28 (words in place) and 29 (words in a table at the end).
const WORDS_IN_PLACE: u32 = 0x0756_4428;
const WORDS_IN_TABLE: u32 = 0x0756_4429;
/// What stands in an entry before its values: state, time, token, two hashes and a change number.
const HEAD: usize = 60;
const ENTRY: u32 = 8 << 20;
const TABLE: u64 = 32 << 20;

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
fn block<'a>(at: &mut &'a [u8], words: Option<&[&'a [u8]]>, path: &mut Vec<&'a [u8]>, found: &mut (Option<String>, Option<String>)) -> Option<()> {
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

/// The name and the folder of `app`; None where Steam has noted nothing of it, or in a form not known.
pub fn lookup(steam: &Path, app: u32) -> Option<(Option<String>, Option<String>)> {
    let mut file = BufReader::new(File::open(steam.join("appcache").join("appinfo.vdf")).ok()?);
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
    let words = table.map(|_| {
        let mut at = words.get(4..).unwrap_or_default();
        std::iter::from_fn(|| until_nul(&mut at)).collect::<Vec<_>>()
    });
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
