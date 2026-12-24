//! What the helper takes off the internet: https with the built-in roots, from the makers' own hosts alone,
//! where a redirect leads too.

#[cfg(any(windows, test))]
use std::io::Read;

#[cfg(any(windows, test))]
use super::lumagame;

/// GitHub and the host it keeps release files on, Longshot's forge and its file host. This program's own are
/// published where `lumagame::LIST` says.
#[cfg(any(windows, test))]
const HOSTS: [&str; 6] =
    ["api.github.com", "github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com", "git.magicbean.dev", "git-cdn.magicbean.dev"];

#[cfg(any(windows, test))]
fn host(url: &str) -> Option<&str> {
    url.strip_prefix("https://")?.split(['/', '?', '#']).next()
}

#[cfg(any(windows, test))]
fn allowed(url: &str) -> bool {
    host(url).is_some_and(|h| HOSTS.contains(&h) || Some(h) == host(lumagame::LIST))
}

/// Where a redirect from `from` leads, when that may be asked.
#[cfg(any(windows, test))]
fn next(from: &str, location: &str) -> Option<String> {
    let to = match location.strip_prefix('/') {
        Some(path) if !path.starts_with('/') => format!("https://{}/{path}", host(from)?),
        _ => location.to_string(),
    };
    allowed(&to).then_some(to)
}

/// What the address holds, to be read as it comes.
#[cfg(any(windows, test))]
pub fn open(url: &str) -> Result<Box<dyn Read + Send>, String> {
    use std::time::Duration;

    let config = ureq::Agent::config_builder()
        .https_only(true)
        // Each hop is looked at here.
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(30 * 60)))
        .user_agent("lumagame-pc")
        .tls_config(ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(crate::http::crypto()).build())
        .build();
    let agent: ureq::Agent = config.into();
    let mut at = url.to_string();
    if !allowed(&at) {
        return Err("That address is not a maker's.".into());
    }
    for _ in 0..4 {
        let answer = agent.get(&at).call().map_err(|e| format!("The maker's server does not answer: {e}."))?;
        if !answer.status().is_redirection() {
            return Ok(Box::new(answer.into_body().into_reader()));
        }
        at = answer.headers().get("location").and_then(|l| l.to_str().ok()).and_then(|l| next(&at, l)).ok_or("The maker's server points somewhere else.")?;
    }
    Err("The maker's server sends in circles.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_makers_hosts_are_asked_also_after_a_redirect() {
        for good in ["https://github.com/a/b", "https://git-cdn.magicbean.dev/x?y=1", lumagame::LIST] {
            assert!(allowed(good), "{good}");
        }
        for bad in ["http://github.com/a", "https://github.com.evil.net/a", "https://github.com@evil.net/a", "https://github.com:8443/a", "file:///c:/x", "//github.com/a"] {
            assert!(!allowed(bad), "{bad}");
            assert!(open(bad).is_err(), "{bad}");
        }
        let from = "https://git.magicbean.dev/r/download/x";
        assert_eq!(next(from, "/attachments/1").as_deref(), Some("https://git.magicbean.dev/attachments/1"));
        assert_eq!(next(from, "https://git-cdn.magicbean.dev/1").as_deref(), Some("https://git-cdn.magicbean.dev/1"));
        assert_eq!(next(from, "https://evil.net/1"), None);
        assert_eq!(next(from, "//evil.net/1"), None);
    }
}
