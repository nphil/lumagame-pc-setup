//! HTTPS with a certificate of the PC's own. The limits here keep a hostile machine in the network from
//! holding the program: connections are counted, everything that is waited for has a time limit, and no
//! request is larger than 256 kB.
//!
//! The home route is one address for every phone and tablet, and each open page holds a connection for its
//! events, so an address gets many of them.
//!
//! The TV has a port of its own, where a connection proves it holds the key of a client certificate. A browser
//! is never asked for one: asked on the page's port, it could show a dialog to choose from the certificates it has.

use std::collections::HashMap;
use std::convert::Infallible;
use std::io::{self, Write};
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use base64::Engine as _;
use bytes::Bytes;
use http_body_util::{BodyExt, Either, Full, LengthLimitError, Limited};
use hyper::body::{Body, Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use rustls::client::danger::HandshakeSignatureValid;
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, ServerConfig, SignatureScheme};
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;
use tokio_rustls::TlsAcceptor;

use crate::api::{self, Reply};
use crate::app::App;
use crate::store::{self, log};

pub const PORT: u16 = 47700;
/// The TV's: `/now`, for a certificate Punktfunk has paired.
pub const TV_PORT: u16 = PORT + 1;
const LARGEST: usize = 256 * 1024;
const PATIENCE: Duration = Duration::from_secs(10);
const CONNECTIONS: usize = 96;
const PER_ADDRESS: usize = 48;
/// Of those, how many may be connections that have not shown a token: of one address, and in all.
const STRANGERS_PER_ADDRESS: usize = 8;
const STRANGERS: usize = 48;

/// TLS through `ring`. rustls would rather have `aws-lc`, for its post-quantum keys, but that needs a C and
/// assembly toolchain for Windows, and what travels here stays in the home.
#[allow(deprecated)]
pub fn crypto() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// The private key, in a file only this program's account may read, from before the first byte is in it.
fn write_key(path: &Path, pem: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp)?;
    #[cfg(windows)]
    crate::win::sys::only_for_this_account(&tmp)?;
    file.write_all(pem.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)
}

/// How each port answers TLS, with the same certificate of the PC's.
pub struct Tls {
    pub page: Arc<ServerConfig>,
    pub tv: Arc<ServerConfig>,
}

/// Takes any client certificate: whose it is, is decided by its fingerprint afterwards. That the caller holds
/// its key is what the handshake proves, so the signature is checked in full.
#[derive(Debug)]
struct AnyKey(WebPkiSupportedAlgorithms);

impl ClientCertVerifier for AnyKey {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: UnixTime) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, signature, &self.0)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, signature, &self.0)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_schemes()
    }
}

/// The certificate and its key, made at the first start. `names` are written into it.
pub fn certificate(folder: &Path, names: Vec<String>) -> Result<(Vec<u8>, Tls), String> {
    let (cert_at, key_at) = (folder.join("cert.pem"), folder.join("key.pem"));
    let fail = |e: &dyn std::fmt::Display| format!("The certificate cannot be used: {e}");
    if !cert_at.exists() || !key_at.exists() {
        std::fs::create_dir_all(folder).map_err(|e| fail(&e))?;
        let made = rcgen::generate_simple_self_signed(names).map_err(|e| fail(&e))?;
        write_key(&key_at, &made.signing_key.serialize_pem()).map_err(|e| fail(&e))?;
        store::write_atomic(&cert_at, made.cert.pem().as_bytes()).map_err(|e| fail(&e))?;
    }
    let cert = CertificateDer::from_pem_file(&cert_at).map_err(|e| fail(&e))?;
    let key = PrivateKeyDer::from_pem_file(&key_at).map_err(|e| fail(&e))?;
    let der = cert.to_vec();
    let config = |clients: Option<Arc<dyn ClientCertVerifier>>| {
        let builder = ServerConfig::builder_with_provider(crypto()).with_safe_default_protocol_versions()?;
        let builder = match clients {
            Some(clients) => builder.with_client_cert_verifier(clients),
            None => builder.with_no_client_auth(),
        };
        let mut config = builder.with_single_cert(vec![cert.clone()], key.clone_key())?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok::<_, rustls::Error>(Arc::new(config))
    };
    let page = config(None).map_err(|e| fail(&e))?;
    let tv = config(Some(Arc::new(AnyKey(crypto().signature_verification_algorithms)))).map_err(|e| fail(&e))?;
    Ok((der, Tls { page, tv }))
}

/// A certificate's SHA-256 as Punktfunk writes it, which is how it names the devices paired with it.
fn paired_as(certificate: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, certificate).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// What the home route knows the PC by.
pub fn fingerprint(certificate: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, certificate);
    digest.as_ref().iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

/// The SHA-256 of a certificate's public key (its SubjectPublicKeyInfo) in base64, which is how a browser is
/// told to accept one key and no other.
pub fn pin(certificate: &[u8]) -> Option<String> {
    let certificate = CertificateDer::from(certificate);
    let key = webpki::EndEntityCert::try_from(&certificate).ok()?.subject_public_key_info();
    Some(base64::engine::general_purpose::STANDARD.encode(ring::digest::digest(&ring::digest::SHA256, &key)))
}

/// The events of one page, as a body that goes on.
pub struct Events(mpsc::Receiver<Bytes>);

impl Body for Events {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.0.poll_recv(context).map(|event| event.map(|bytes| Ok(Frame::data(bytes))))
    }
}

fn response(reply: Reply) -> Response<Either<Full<Bytes>, Events>> {
    let mut builder = Response::builder().status(reply.status);
    for (name, value) in &reply.headers {
        builder = builder.header(*name, value);
    }
    let body = match reply.body {
        api::Body::Full(bytes) => Either::Left(Full::new(bytes)),
        api::Body::Events(events) => Either::Right(Events(events)),
    };
    builder.body(body).unwrap_or_else(|_| {
        let mut response = Response::new(Either::Left(Full::default()));
        *response.status_mut() = hyper::StatusCode::INTERNAL_SERVER_ERROR;
        response
    })
}

/// `tv` is set on the TV's port: the fingerprint of the certificate the connection holds the key of.
async fn answer(app: Arc<App>, slot: Arc<Slot>, tv: Option<Arc<str>>, request: Request<Incoming>) -> Result<Response<Either<Full<Bytes>, Events>>, Infallible> {
    let from = slot.from;
    let (head, body) = request.into_parts();
    let body = match timeout(PATIENCE, Limited::new(body, LARGEST).collect()).await {
        Ok(Ok(body)) => body.to_bytes().to_vec(),
        Ok(Err(e)) if e.is::<LengthLimitError>() => return Ok(response(api::refuse(413, "That request is too large."))),
        Ok(Err(_)) => return Ok(response(api::refuse(400, "That request broke off."))),
        Err(_) => return Ok(response(api::refuse(408, "That request took too long."))),
    };
    let request = Request::from_parts(head, body);
    // The API reads files and waits for the helper, which the one thread of the server must not.
    let reply = tokio::task::spawn_blocking(move || match tv {
        Some(certificate) => {
            // Judged at every request, so that a TV unpaired in Punktfunk is out on an open connection too.
            let caller = api::tv_caller(&app, &request, &certificate);
            if caller.is_some() {
                slot.prove();
            }
            api::handle_tv(&app, &request, caller)
        }
        None => {
            if !slot.known.load(Ordering::Relaxed) && api::knows(&app, &request) {
                slot.prove();
            }
            api::handle(&app, &request, from)
        }
    })
    .await;
    Ok(response(reply.unwrap_or_else(|_| api::refuse(500, "Something went wrong."))))
}

/// The connections of each address. A connection is a stranger's until it has carried a request of somebody who
/// is in, and strangers get few of them, so that they cannot take the places of those who are.
#[derive(Default)]
struct Open(Mutex<HashMap<IpAddr, Held>>);

#[derive(Default, Clone, Copy)]
struct Held {
    all: usize,
    strangers: usize,
}

/// One connection's place, given back when it ends.
struct Slot {
    open: Arc<Open>,
    from: IpAddr,
    known: AtomicBool,
}

impl Open {
    fn take(self: &Arc<Self>, from: IpAddr) -> Option<Slot> {
        let mut open = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let here = open.get(&from).copied().unwrap_or_default();
        if here.all >= PER_ADDRESS
            || here.strangers >= STRANGERS_PER_ADDRESS
            || open.values().map(|h| h.all).sum::<usize>() >= CONNECTIONS
            || open.values().map(|h| h.strangers).sum::<usize>() >= STRANGERS
        {
            return None;
        }
        open.insert(from, Held { all: here.all + 1, strangers: here.strangers + 1 });
        Some(Slot { open: self.clone(), from, known: AtomicBool::new(false) })
    }
}

impl Slot {
    /// The connection has shown who it is.
    fn prove(&self) {
        let mut open = self.open.0.lock().unwrap_or_else(|e| e.into_inner());
        if !self.known.swap(true, Ordering::Relaxed)
            && let Some(here) = open.get_mut(&self.from)
        {
            here.strangers -= 1;
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut open = self.open.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(here) = open.get_mut(&self.from) {
            here.all -= 1;
            if !self.known.load(Ordering::Relaxed) {
                here.strangers -= 1;
            }
            if here.all == 0 {
                open.remove(&self.from);
            }
        }
    }
}

async fn accept(app: Arc<App>, listener: tokio::net::TcpListener, tls: TlsAcceptor, for_tv: bool, open: Arc<Open>) {
    loop {
        let (stream, peer): (_, SocketAddr) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(e) => {
                log(&format!("a connection could not be taken: {e}"));
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        };
        let from = peer.ip().to_canonical();
        let Some(slot) = open.take(from) else { continue };
        let (app, tls) = (app.clone(), tls.clone());
        tokio::spawn(async move {
            let slot = Arc::new(slot);
            let Ok(Ok(stream)) = timeout(PATIENCE, tls.accept(stream)).await else { return };
            let certificate: Option<Arc<str>> = stream.get_ref().1.peer_certificates().and_then(<[_]>::first).map(|c| paired_as(c).into());
            // The TV's port answers nobody without one; the handshake has required it.
            if for_tv != certificate.is_some() {
                return;
            }
            let service = service_fn(move |request| answer(app.clone(), slot.clone(), certificate.clone(), request));
            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(PATIENCE)
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

/// Serves until `stop` turns true.
pub fn serve(app: Arc<App>, page: Vec<TcpListener>, tv: Vec<TcpListener>, tls: Tls, mut stop: watch::Receiver<bool>) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().max_blocking_threads(8).build()?;
    runtime.block_on(async {
        let open = Arc::new(Open::default());
        for (listeners, config, for_tv) in [(page, tls.page, false), (tv, tls.tv, true)] {
            for listener in listeners {
                listener.set_nonblocking(true)?;
                let listener = tokio::net::TcpListener::from_std(listener)?;
                tokio::spawn(accept(app.clone(), listener, TlsAcceptor::from(config.clone()), for_tv, open.clone()));
            }
        }
        let _ = stop.wait_for(|&stop| stop).await;
        io::Result::Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpStream;


    /// Made by `openssl req -x509`, and its pin by `openssl x509 -pubkey | openssl pkey -pubin -outform der |
    /// openssl dgst -sha256 -binary | base64`.
    const OTHERS: &[u8] = b"-----BEGIN CERTIFICATE-----
MIIBlDCCATmgAwIBAgIUVEtV62WV1drgaXbup/Gej/OKeA0wCgYIKoZIzj0EAwIw
FDESMBAGA1UEAwwJbG9jYWxob3N0MB4XDTI2MTIyNDAyMTUxN1oXDTM2MTIyMTAy
MTUxN1owFDESMBAGA1UEAwwJbG9jYWxob3N0MFkwEwYHKoZIzj0CAQYIKoZIzj0D
AQcDQgAELUzZpS52tiPI6LF6KU/wpj7HJkpeY9mk1Vos8kG8IgQmRPr49ytrEgH2
Kkoa9Gmm5Cq0JwdAGDNDhWBZE0uxAqNpMGcwHQYDVR0OBBYEFL8U7TdffB8YijHI
4KywkCNUAMoRMB8GA1UdIwQYMBaAFL8U7TdffB8YijHI4KywkCNUAMoRMA8GA1Ud
EwEB/wQFMAMBAf8wFAYDVR0RBA0wC4IJbG9jYWxob3N0MAoGCCqGSM49BAMCA0kA
MEYCIQCQ3ueFyYsXGVyUFpgEcjz7wVKwYgfikbCRyuGRPqIC0QIhAMs7A63UFPYX
EvB+7Q1miLvza2gZv7wjhE2XSkEGaWsv
-----END CERTIFICATE-----
";

    #[test]
    fn a_certificates_pin_is_the_one_openssl_gives() {
        let certificate = CertificateDer::from_pem_slice(OTHERS).unwrap();
        assert_eq!(pin(&certificate).as_deref(), Some("XlhoQHI7vDMqjVuLOPrEVNXJSUi/3Be9BDs2CpG8bK0="));
        assert_eq!(pin(b"not a certificate"), None);
    }

    /// What a client presents of itself: a certificate, and what it signs the handshake with.
    #[derive(Debug)]
    struct Presents(Arc<rustls::sign::CertifiedKey>);

    impl rustls::client::ResolvesClientCert for Presents {
        fn resolve(&self, _: &[&[u8]], _: &[SignatureScheme]) -> Option<Arc<rustls::sign::CertifiedKey>> {
            Some(self.0.clone())
        }
        fn has_certs(&self) -> bool {
            true
        }
    }

    fn identity() -> (CertificateDer<'static>, rcgen::KeyPair) {
        let made = rcgen::generate_simple_self_signed(vec!["punktfunk-client".into()]).unwrap();
        (made.cert.der().clone(), made.signing_key)
    }

    fn presents(certificate: &CertificateDer<'static>, key: &rcgen::KeyPair) -> Arc<Presents> {
        let key = PrivateKeyDer::try_from(key.serialize_der()).unwrap();
        let key = crypto().key_provider.load_private_key(key).unwrap();
        Arc::new(Presents(Arc::new(rustls::sign::CertifiedKey::new(vec![certificate.clone()], key))))
    }

    type Tried = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

    fn client_as(at: SocketAddr, certificate: &[u8], version: &'static rustls::SupportedProtocolVersion, who: Option<Arc<Presents>>) -> Tried {
        let mut roots = rustls::RootCertStore::empty();
        roots.add(CertificateDer::from(certificate.to_vec())).unwrap();
        let builder = rustls::ClientConfig::builder_with_provider(crypto()).with_protocol_versions(&[version]).unwrap().with_root_certificates(roots);
        let config = match who {
            Some(who) => builder.with_client_cert_resolver(who),
            None => builder.with_no_client_auth(),
        };
        let connection = rustls::ClientConnection::new(Arc::new(config), "localhost".try_into().unwrap()).unwrap();
        let socket = TcpStream::connect(at).unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        rustls::StreamOwned::new(connection, socket)
    }

    fn client(at: SocketAddr, certificate: &[u8]) -> Tried {
        client_as(at, certificate, &rustls::version::TLS13, None)
    }

    fn exchange(mut stream: Tried, request: &[u8]) -> String {
        // The server may answer and close while a too large body is still on its way.
        let _ = stream.write_all(request);
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        String::from_utf8_lossy(&answer).into_owned()
    }

    fn ask(at: SocketAddr, certificate: &[u8], request: &[u8]) -> String {
        exchange(client(at, certificate), request)
    }

    #[test]
    fn over_tls_with_the_headers_and_nothing_over_the_limit() {
        let bed = crate::fake::Bed::new();
        let folder = bed.dir.path().join("pc");
        let (cert, tls) = certificate(&folder, vec!["localhost".into()]).unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::MetadataExt::mode(&std::fs::metadata(folder.join("key.pem")).unwrap()) & 0o777, 0o600);
        assert_eq!(certificate(&folder, Vec::new()).unwrap().0, cert, "made once");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let (stop, stopped) = watch::channel(false);
        let app = bed.app.clone();
        let server = std::thread::spawn(move || serve(app, vec![listener], Vec::new(), tls, stopped));

        let page = ask(at, &cert, b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        for header in ["content-security-policy: default-src 'self'", "frame-ancestors 'none'", "x-content-type-options: nosniff", "referrer-policy: no-referrer"] {
            assert!(page.contains(header), "{header}");
        }
        assert!(!page.to_lowercase().contains("access-control-"));
        let large = format!("POST /api/v1/pair HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", LARGEST + 1, " ".repeat(LARGEST + 1));
        assert!(ask(at, &cert, large.as_bytes()).starts_with("HTTP/1.1 413"));

        stop.send(true).unwrap();
        server.join().unwrap().unwrap();
    }

    #[test]
    fn strangers_get_few_connections_and_those_who_are_in_keep_theirs() {
        let open = Arc::new(Open::default());
        let address = |n: u8| IpAddr::from([192, 168, 1, n]);
        let mut strangers: Vec<Slot> = (0..STRANGERS_PER_ADDRESS).map(|_| open.take(address(1)).unwrap()).collect();
        assert!(open.take(address(1)).is_none(), "a ninth stranger");
        assert!(open.take(address(2)).is_some(), "another address is not affected");

        // One that shows a token makes room for a stranger again, up to the limit of its address.
        let mut known = Vec::new();
        for slot in strangers.drain(..) {
            slot.prove();
            slot.prove();
            known.push(slot);
        }
        while known.len() < PER_ADDRESS {
            let slot = open.take(address(1)).unwrap();
            slot.prove();
            known.push(slot);
        }
        assert!(open.take(address(1)).is_none(), "the address is full");

        // Strangers from many addresses cannot fill the whole server.
        drop(known);
        let many: Vec<Slot> = (2..2 + STRANGERS as u8).map(|n| open.take(address(n)).unwrap()).collect();
        assert!(open.take(address(200)).is_none());
        drop(many);
        assert!(open.0.lock().unwrap().is_empty(), "every place is given back");
    }

    #[test]
    fn a_request_with_a_token_makes_its_connection_known() {
        let bed = crate::fake::Bed::new();
        let folder = bed.dir.path().join("pc");
        let (cert, tls) = certificate(&folder, vec!["localhost".into()]).unwrap();
        let (_, token) = bed.app.keys.lock().unwrap().agent("Agent", None, crate::store::now_ms()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let (stop, stopped) = watch::channel(false);
        let app = bed.app.clone();
        let server = std::thread::spawn(move || serve(app, vec![listener], Vec::new(), tls, stopped));

        // Connections are taken in the order they are made: these hold all but one of the strangers' places.
        let idle: Vec<TcpStream> = (1..STRANGERS_PER_ADDRESS).map(|_| TcpStream::connect(at).unwrap()).collect();
        let mut agent = client(at, &cert);
        agent.write_all(format!("GET /api/v1/now HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\n\r\n").as_bytes()).unwrap();
        let mut start = [0; 12];
        agent.read_exact(&mut start).unwrap();
        assert_eq!(&start, b"HTTP/1.1 200");
        // Its connection is still open, and yet there is room for one more stranger.
        let page = ask(at, &cert, b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");

        drop((idle, agent));
        stop.send(true).unwrap();
        server.join().unwrap().unwrap();
    }

    #[test]
    fn the_tv_port_takes_a_paired_certificate_for_now_and_nothing_else() {
        let helper = crate::fake::PairedHelper::default();
        let bed = crate::fake::Bed::with_helper(Box::new(helper.clone()));
        let (cert, tls) = certificate(&bed.dir.path().join("pc"), vec!["localhost".into()]).unwrap();
        let (tv, stranger) = (identity(), identity());
        *helper.0.lock().unwrap() = Some(vec![paired_as(&tv.0)]);
        let (_, token) = bed.app.keys.lock().unwrap().agent("Agent", None, crate::store::now_ms()).unwrap();
        let bind = || TcpListener::bind("127.0.0.1:0").unwrap();
        let (page, port) = (bind(), bind());
        let (page_at, at) = (page.local_addr().unwrap(), port.local_addr().unwrap());
        let (stop, stopped) = watch::channel(false);
        let app = bed.app.clone();
        let server = std::thread::spawn(move || serve(app, vec![page], vec![port], tls, stopped));

        let request = |line: &str, more: &str| format!("{line} HTTP/1.1\r\nHost: localhost\r\n{more}Connection: close\r\n\r\n").into_bytes();
        let now = request("GET /api/v1/now", "");
        for version in [&rustls::version::TLS12, &rustls::version::TLS13] {
            let answer = exchange(client_as(at, &cert, version, Some(presents(&tv.0, &tv.1))), &now);
            assert!(answer.starts_with("HTTP/1.1 200") && answer.contains("\"card\""), "{answer}");
            // The paired certificate, signed for with another key.
            assert_eq!(exchange(client_as(at, &cert, version, Some(presents(&tv.0, &stranger.1))), &now), "");
        }
        let as_who = |at, who: &(CertificateDer<'static>, rcgen::KeyPair), request: &[u8]| {
            exchange(client_as(at, &cert, &rustls::version::TLS13, Some(presents(&who.0, &who.1))), request).chars().take(12).collect::<String>()
        };
        assert_eq!(as_who(at, &stranger, &now), "HTTP/1.1 401", "not paired");
        assert_eq!(ask(at, &cert, &now), "", "no certificate, no answer");
        assert_eq!(as_who(at, &tv, &request("GET /api/v1/now", "Authorization: Bearer nothing\r\n")), "HTTP/1.1 401", "a token is all that counts");
        assert_eq!(as_who(at, &stranger, &request("GET /api/v1/now", &format!("Authorization: Bearer {token}\r\n"))), "HTTP/1.1 200");
        for other in ["GET /api/v1/parts", "GET /", "POST /api/v1/now", "GET /first/code", "POST /api/v1/shelf/steam:1/format", "POST /api/v1/parts/frames/off"] {
            assert_eq!(as_who(at, &tv, &request(other, "")), "HTTP/1.1 404", "{other}");
        }
        // The shelf and the jobs on a game, for a paired TV alone.
        assert_eq!(as_who(at, &tv, &request("GET /api/v1/shelf", "")), "HTTP/1.1 200");
        let update = request("POST /api/v1/shelf/steam%3A1/update", "Content-Length: 0\r\n");
        assert_eq!(as_who(at, &tv, &update), "HTTP/1.1 409", "it reaches the job, which has no Steam here");
        assert_eq!(as_who(at, &stranger, &update), "HTTP/1.1 401");
        assert_eq!(as_who(at, &stranger, &request("GET /api/v1/shelf", "")), "HTTP/1.1 401");
        assert_eq!(as_who(page_at, &tv, &now), "HTTP/1.1 401", "the page's port does not ask for a certificate");

        stop.send(true).unwrap();
        server.join().unwrap().unwrap();
    }
}
