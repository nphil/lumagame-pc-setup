//! Punktfunk's management API on this PC, asked as its own tools ask it: the address and the token are what
//! it wrote into its folder, and only its own certificate is accepted (clients/… `ctl`, which pins the same).

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};

const PATIENCE: Duration = Duration::from_secs(3);

/// Exactly this certificate and no other; who signed it does not matter.
#[derive(Debug)]
struct Pinned(CertificateDer<'static>, Arc<CryptoProvider>);

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, end: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        if end.as_ref() == self.0.as_ref() {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("this is not Punktfunk's certificate".into()))
        }
    }
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, signature, &self.1.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, signature, &self.1.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.1.signature_verification_algorithms.supported_schemes()
    }
}

/// The value of a `NAME=value` file, or the file's one line.
fn written(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let line = text.lines().next()?.trim();
    Some(line.split_once('=').map_or(line, |(_, value)| value).to_string())
}

/// The body of `GET path`, when it is answered with 200 and is at most `limit` bytes.
pub fn get(folder: &Path, path: &str, limit: usize) -> Result<Vec<u8>, String> {
    let gone = |what: &str| format!("Punktfunk cannot be asked: {what}.");
    let endpoint = written(&folder.join("mgmt-endpoint")).ok_or_else(|| gone("it has not said where it listens"))?;
    let at: SocketAddr = endpoint.trim_start_matches("https://").trim_end_matches('/').parse().map_err(|_| gone("its address cannot be read"))?;
    // The token goes to this PC and nowhere else.
    if !at.ip().is_loopback() {
        return Err(gone("its address is not on this PC"));
    }
    let token = written(&folder.join("mgmt-token")).filter(|t| t.bytes().all(|b| b.is_ascii_graphic())).ok_or_else(|| gone("its key cannot be read"))?;
    let certificate = ["native-cert.pem", "cert.pem"]
        .iter()
        .find_map(|name| CertificateDer::from_pem_file(folder.join(name)).ok())
        .ok_or_else(|| gone("its certificate cannot be read"))?;
    let provider = crate::http::crypto();
    let config = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|_| gone("no encryption"))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned(certificate, provider)))
        .with_no_client_auth();
    fetch(at, Arc::new(config), path, &token, limit).map_err(|e| gone(&e.to_string()))
}

/// HTTP/1.0, so that the answer ends where the connection ends.
fn fetch(at: SocketAddr, config: Arc<ClientConfig>, path: &str, token: &str, limit: usize) -> io::Result<Vec<u8>> {
    let socket = TcpStream::connect_timeout(&at, PATIENCE)?;
    socket.set_read_timeout(Some(PATIENCE))?;
    socket.set_write_timeout(Some(PATIENCE))?;
    let name = ServerName::try_from("localhost").map_err(io::Error::other)?;
    let mut stream = StreamOwned::new(ClientConnection::new(config, name).map_err(io::Error::other)?, socket);
    stream.write_all(format!("GET {path} HTTP/1.0\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\n\r\n").as_bytes())?;
    let mut answer = Vec::new();
    // Room for the headers besides the body.
    match (&mut stream).take(limit as u64 + 8192).read_to_end(&mut answer) {
        Ok(_) => {}
        // Closing without saying goodbye is how some servers end an answer.
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {}
        Err(e) => return Err(e),
    }
    let head = answer.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| io::Error::other("its answer is cut off"))?;
    let headers = String::from_utf8_lossy(&answer[..head]).to_ascii_lowercase();
    if headers.split_whitespace().nth(1) != Some("200") {
        return Err(io::Error::other("it refused"));
    }
    let body = answer.split_off(head + 4);
    let said = headers.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse::<usize>().ok());
    if body.len() > limit || said.is_some_and(|said| said != body.len()) {
        return Err(io::Error::other("its answer is not the size it said"));
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A server with the certificate in `folder`, answering one request with `answer`.
    fn punktfunk(folder: &Path, answer: &'static str) -> std::thread::JoinHandle<String> {
        let config = crate::http::certificate(folder, vec!["localhost".into()]).unwrap().1.page;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        std::fs::write(folder.join("mgmt-endpoint"), format!("PUNKTFUNK_MGMT_URL=https://{}\n", listener.local_addr().unwrap())).unwrap();
        std::fs::write(folder.join("mgmt-token"), "PUNKTFUNK_MGMT_TOKEN=abc123\n").unwrap();
        std::thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            let mut stream = StreamOwned::new(rustls::ServerConnection::new(config).unwrap(), socket);
            let mut request = [0; 512];
            let Ok(n) = stream.read(&mut request) else { return String::new() };
            let _ = stream.write_all(answer.as_bytes());
            stream.conn.send_close_notify();
            let _ = stream.flush();
            String::from_utf8_lossy(&request[..n]).into_owned()
        })
    }

    #[test]
    fn the_token_goes_to_punktfunk_and_its_answer_comes_back_within_its_size() {
        let dir = tempfile::tempdir().unwrap();
        let server = punktfunk(dir.path(), "HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        assert_eq!(get(dir.path(), "/api/v1/status", 100).unwrap(), b"{}");
        assert!(server.join().unwrap().contains("Authorization: Bearer abc123"));

        for lie in ["HTTP/1.0 200 OK\r\nContent-Length: 900\r\n\r\n{}", "HTTP/1.0 200 OK\r\n\r\n0123456789A", "HTTP/1.0 401 Unauthorized\r\n\r\n"] {
            let dir = tempfile::tempdir().unwrap();
            punktfunk(dir.path(), lie);
            assert!(get(dir.path(), "/x", 10).is_err(), "{lie}");
        }
    }

    #[test]
    fn another_certificate_or_another_machine_gets_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let server = punktfunk(dir.path(), "HTTP/1.0 200 OK\r\n\r\n");
        let other = tempfile::tempdir().unwrap();
        crate::http::certificate(other.path(), vec!["localhost".into()]).unwrap();
        std::fs::copy(other.path().join("cert.pem"), dir.path().join("cert.pem")).unwrap();
        assert!(get(dir.path(), "/x", 10).is_err());
        assert_eq!(server.join().unwrap(), "", "the token was never sent");
        std::fs::write(dir.path().join("mgmt-endpoint"), "PUNKTFUNK_MGMT_URL=https://192.168.1.9:47990\n").unwrap();
        assert!(get(dir.path(), "/x", 10).unwrap_err().contains("not on this PC"));
    }
}
