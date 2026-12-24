//! Valve's KeyValues as text, which Steam keeps its libraries and each game's manifest in. Read whole and written
//! back in Steam's own form, so that nothing it noted is lost.

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Map(Map),
}

/// In the file's order. Steam does not mind the case of a key.
pub type Map = Vec<(String, Value)>;

/// Deeper than any of Steam's files goes; a file that does is not one.
const DEPTH: usize = 16;

pub fn get<'a>(map: &'a Map, key: &str) -> Option<&'a Value> {
    map.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

pub fn text<'a>(map: &'a Map, key: &str) -> Option<&'a str> {
    match get(map, key)? {
        Value::Text(text) => Some(text),
        Value::Map(_) => None,
    }
}

pub fn map<'a>(map: &'a Map, key: &str) -> Option<&'a Map> {
    match get(map, key)? {
        Value::Map(map) => Some(map),
        Value::Text(_) => None,
    }
}

pub fn set(map: &mut Map, key: &str, value: impl Into<String>) {
    let value = Value::Text(value.into());
    match map.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
        Some((_, old)) => *old = value,
        None => map.push((key.into(), value)),
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

fn next(chars: &mut std::iter::Peekable<std::str::Chars>) -> Option<Option<Token>> {
    loop {
        return Some(Some(match chars.next() {
            None => return Some(None),
            Some(c) if c.is_whitespace() || c == '\u{feff}' => continue,
            Some('/') if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
                continue;
            }
            Some('{') => Token::Open,
            Some('}') => Token::Close,
            Some('"') => {
                let mut text = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => text.push(match chars.next()? {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        }),
                        other => text.push(other),
                    }
                }
                Token::Text(text)
            }
            Some(_) => return None,
        }));
    }
}

fn body(chars: &mut std::iter::Peekable<std::str::Chars>, depth: usize) -> Option<Map> {
    let mut map = Map::new();
    loop {
        let key = match next(chars)? {
            None => return (depth == 0).then_some(map),
            Some(Token::Close) => return (depth > 0).then_some(map),
            Some(Token::Open) => return None,
            Some(Token::Text(key)) => key,
        };
        let value = match next(chars)?? {
            Token::Text(text) => Value::Text(text),
            Token::Open if depth < DEPTH => Value::Map(body(chars, depth + 1)?),
            _ => return None,
        };
        map.push((key, value));
    }
}

/// None for a file that is cut short or is not one of these.
pub fn parse(source: &str) -> Option<Map> {
    body(&mut source.chars().peekable(), 0)
}

fn quote(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
}

fn put(out: &mut String, map: &Map, depth: usize) {
    let indent = |out: &mut String| out.extend(std::iter::repeat_n('\t', depth));
    for (key, value) in map {
        indent(out);
        quote(out, key);
        match value {
            Value::Text(text) => {
                out.push_str("\t\t");
                quote(out, text);
                out.push('\n');
            }
            Value::Map(map) => {
                out.push('\n');
                indent(out);
                out.push_str("{\n");
                put(out, map, depth + 1);
                indent(out);
                out.push_str("}\n");
            }
        }
    }
}

pub fn write(map: &Map) -> String {
    let mut out = String::new();
    put(&mut out, map, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_is_written_back_with_nothing_lost() {
        let source = "\"AppState\"\n{\n\t\"appid\"\t\t\"400\"\n\t\"name\"\t\t\"A \\\"quoted\\\" \\\\ name\"\n\t\"UserConfig\"\n\t{\n\t\t\"language\"\t\t\"english\"\n\t}\n}\n";
        let read = parse(source).unwrap();
        assert_eq!(write(&read), source);
        assert_eq!(text(map(&read, "appstate").unwrap(), "NAME"), Some(r#"A "quoted" \ name"#));
    }

    #[test]
    fn a_file_cut_short_or_no_file_of_these_is_none() {
        for bad in ["\"AppState\"\n{\n\t\"appid\"\t\t\"400\"\n", "\"a\" \"b", "}", "MZ\u{0}\u{1}"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
        assert_eq!(parse(&"\"a\"{".repeat(100)), None);
    }
}
