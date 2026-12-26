//! Which version is newest, asked of the makers' own release lists.

use std::cmp::Ordering;
#[cfg(any(windows, test))]
use std::time::Duration;

use serde_json::Value;

/// A release list, and where the version stands in it.
#[derive(Clone, Copy)]
pub struct Source {
    pub url: &'static str,
    pub pick: fn(&Value) -> Option<&str>,
}

pub trait Fetch: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// The internet, with a limit on how long and how much: a source that hangs or sends without end costs
/// neither memory nor a thread for long.
#[cfg(any(windows, test))]
pub struct Web {
    agent: ureq::Agent,
    limit: u64,
}

#[cfg(any(windows, test))]
impl Web {
    pub fn new(connect: Duration, all: Duration, limit: u64) -> Web {
        let config = ureq::Agent::config_builder()
            .timeout_connect(Some(connect))
            .timeout_global(Some(all))
            .user_agent("lumagame-pc")
            .max_redirects(3)
            .tls_config(ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(crate::http::crypto()).build())
            .build();
        Web { agent: config.into(), limit }
    }
}

#[cfg(any(windows, test))]
impl Default for Web {
    fn default() -> Web {
        Web::new(Duration::from_secs(5), Duration::from_secs(15), 1 << 20)
    }
}

#[cfg(any(windows, test))]
impl Fetch for Web {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let mut answer = self.agent.get(url).call().map_err(|e| e.to_string())?;
        answer.body_mut().with_config().limit(self.limit).read_to_vec().map_err(|e| e.to_string())
    }
}

/// A version as it is shown and compared: `v4.3.1` is `4.3.1`. Anything that does not look like one is dropped,
/// whatever a source says.
pub fn clean(text: &str) -> Option<&str> {
    let text = text.trim();
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    (text.len() <= 32 && text.starts_with(|c: char| c.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c)))
        .then_some(text)
}

pub fn newest_of(source: &Source, fetch: &dyn Fetch) -> Result<String, String> {
    let body = fetch.get(source.url)?;
    let value: Value = serde_json::from_slice(&body).map_err(|_| "the answer is not JSON".to_string())?;
    (source.pick)(&value).and_then(clean).map(str::to_string).ok_or_else(|| "the answer has no version".to_string())
}

/// The numbers of a version before any suffix, without trailing zeros.
fn numbers(version: &str) -> Vec<u64> {
    let mut numbers: Vec<u64> = version.split(['-', '+']).next().unwrap_or("").split('.').map_while(|n| n.parse().ok()).collect();
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    numbers
}

pub fn newer(newest: &str, installed: &str) -> bool {
    let (Some(newest), Some(installed)) = (clean(newest), clean(installed)) else { return false };
    numbers(newest).cmp(&numbers(installed)) == Ordering::Greater
}

/// Whether neither is newer than the other: makers write one version with a `v` before it or a zero after it.
pub fn same(one: &str, other: &str) -> bool {
    !newer(one, other) && !newer(other, one)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Instant;

    #[test]
    fn versions_are_compared_by_their_numbers() {
        for (newest, installed) in [("4.3.1", "4.3.0"), ("v1.10.0", "1.9.9"), ("621.47", "610.88"), ("0.50", "0.49.3")] {
            assert!(newer(newest, installed), "{newest} {installed}");
            assert!(!newer(installed, newest), "{installed} {newest}");
        }
        for (a, b) in [("4.3.0", "4.3"), ("v1.8.1", "1.8.1"), ("0.49.0-canary.3", "0.49.0"), ("latest", "1.0"), ("2.0", "installed")] {
            assert!(!newer(a, b), "{a} {b}");
        }
    }

    #[test]
    fn only_what_looks_like_a_version_is_taken() {
        assert_eq!(clean("v4.3.1"), Some("4.3.1"));
        for bad in ["<script>", "1.0 && calc", "", "v", &"1".repeat(33)] {
            assert_eq!(clean(bad), None, "{bad}");
        }
    }

    /// A source on this machine that reads the request and then does `answer`.
    fn source(answer: impl FnOnce(&mut std::net::TcpStream) + Send + 'static) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let _ = stream.read(&mut [0; 1024]);
            answer(&mut stream);
        });
        url
    }

    fn web() -> Web {
        Web::new(Duration::from_millis(200), Duration::from_millis(200), 1000)
    }

    #[test]
    fn a_source_that_hangs_is_given_up_on() {
        let (keep, wait) = std::sync::mpsc::channel::<()>();
        let url = source(move |_| {
            let _ = wait.recv();
        });
        let started = Instant::now();
        assert!(web().get(&url).is_err());
        assert!(started.elapsed() < Duration::from_millis(900));
        drop(keep);
    }

    #[test]
    fn a_source_that_is_not_there_is_an_error() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(web().get(&format!("http://{free}/")).is_err());
    }

    #[test]
    fn a_source_that_lies_about_its_size_is_cut_off() {
        let endless = source(|s| {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
            let _ = s.write_all(&[b'x'; 5000]);
        });
        assert!(web().get(&endless).is_err());
        let short = source(|s| {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 900\r\n\r\nshort");
        });
        assert!(web().get(&short).is_err());
    }
}
