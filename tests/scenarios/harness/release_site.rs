//! A stand-in for GitHub's releases pages, so that a check of an install script asks
//! nothing of another machine (`Composition/The checks`): an HTTP/1.1 server on
//! `127.0.0.1`, on a port the system chose, answering what the script asks of the base
//! `base()` names, its `GIT_DUPE_RELEASES_URL`, as GitHub answers it for a repository's
//! releases, and serving the script itself where a run fetches it first:
//!
//! - `<base>/latest`: a 302 to `<base>/tag/<tag>`, the latest release's page;
//! - `<base>/tag/<tag>`: 200;
//! - `<base>/download/<tag>/<name>`: 200 with the bytes of the file `name` it serves;
//! - `/install.ps1`, once `with_script` gave it, with or without a release: 200 with its
//!   bytes;
//! - every other path, and every path where it serves no release: 404.
//!
//! It answers `GET` and `HEAD` alike, without a body for `HEAD`, every answer with its
//! `Content-Length` and `Connection: close`; any other method is a 404. It records each
//! request line before it answers it, so that once a client has its answer, `asked`
//! holds the request. One thread answers one connection after another, which is all a
//! script asking one request at a time needs, until the site is dropped.

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The path of the releases pages on the site.
const BASE: &str = "/releases";

/// The path of the PowerShell script on the site.
const SCRIPT: &str = "/install.ps1";

/// The path of the Unix script on `ScriptServer`.
const UNIX_SCRIPT: &str = "/install.sh";

/// How long a loopback server waits for a request's head before it drops the connection.
const PATIENCE: Duration = Duration::from_secs(30);

/// How often a non-blocking listener checks its stop flag when a wake-up connect could not
/// be opened (for example under file-descriptor exhaustion).
const POLL_STOP: Duration = Duration::from_millis(5);

/// The one release the site serves, the latest.
struct Release {
    tag: String,
    files: Vec<(String, Vec<u8>)>,
}

pub struct ReleaseSite {
    address: SocketAddr,
    asked: Arc<Mutex<Vec<String>>>,
    script: Arc<Mutex<Option<Vec<u8>>>>,
    stopping: Arc<AtomicBool>,
    answering: Option<JoinHandle<()>>,
}

impl ReleaseSite {
    /// A site whose latest release is `tag`, its files each a name and its bytes.
    pub fn serving(tag: &str, files: Vec<(String, Vec<u8>)>) -> ReleaseSite {
        ReleaseSite::start(Some(Release {
            tag: tag.to_owned(),
            files,
        }))
    }

    /// A site with no release, as a repository has before its first.
    pub fn without_a_release() -> ReleaseSite {
        ReleaseSite::start(None)
    }

    fn start(release: Option<Release>) -> ReleaseSite {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap_or_else(|cause| panic!("cannot listen on 127.0.0.1: {cause}"));
        listener
            .set_nonblocking(true)
            .expect("loopback listener accepts non-blocking mode");
        let address = listener.local_addr().unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let script = Arc::new(Mutex::new(None));
        let stopping = Arc::new(AtomicBool::new(false));
        let answering = {
            let (asked, script) = (Arc::clone(&asked), Arc::clone(&script));
            let stopping = Arc::clone(&stopping);
            std::thread::spawn(move || {
                accept_loop(&listener, &stopping, |connection| {
                    answer(
                        connection,
                        address,
                        release.as_ref(),
                        &script,
                        &asked,
                        &stopping,
                    );
                });
            })
        };
        ReleaseSite {
            address,
            asked,
            script,
            stopping,
            answering: Some(answering),
        }
    }

    /// The site serving `bytes` at `script_url`, whether or not it has a release.
    pub fn with_script(self, bytes: Vec<u8>) -> ReleaseSite {
        *self.script.lock().unwrap() = Some(bytes);
        self
    }

    /// The base of the releases pages, as the install scripts take it.
    pub fn base(&self) -> String {
        format!("http://{}{BASE}", self.address)
    }

    /// The address of the script, for the line pasted in the place of GitHub's.
    pub fn script_url(&self) -> String {
        format!("http://{}{SCRIPT}", self.address)
    }

    /// Every request line the site was asked, in order, as `GET /releases/latest
    /// HTTP/1.1`.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    /// The request targets asked of the site, in order, whatever the method.
    pub fn paths_asked(&self) -> Vec<String> {
        self.asked()
            .iter()
            .map(|request| request.split(' ').nth(1).unwrap_or("").to_owned())
            .collect()
    }
}

impl Drop for ReleaseSite {
    fn drop(&mut self) {
        stop_listener(self.address, &self.stopping, &mut self.answering);
    }
}

/// What `ScriptServer` answers for `GET /install.sh`.
#[derive(Clone)]
pub enum ScriptResponse {
    NotFound,
    ServerError,
    Ok(Vec<u8>),
    /// Advertises `Content-Length: bytes.len() + missing`, writes `bytes`, and closes the
    /// connection early so `curl` observes an incomplete transfer.
    Interrupted {
        bytes: Vec<u8>,
        missing: usize,
    },
}

/// A loopback HTTP/1.1 server for outer `curl` fetches of `install.sh`.
pub struct ScriptServer {
    address: SocketAddr,
    asked: Arc<Mutex<Vec<String>>>,
    bytes_sent: Arc<Mutex<Vec<usize>>>,
    stopping: Arc<AtomicBool>,
    answering: Option<JoinHandle<()>>,
}

impl ScriptServer {
    pub fn serving(response: ScriptResponse) -> ScriptServer {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap_or_else(|cause| panic!("cannot listen on 127.0.0.1: {cause}"));
        listener
            .set_nonblocking(true)
            .expect("loopback listener accepts non-blocking mode");
        let address = listener.local_addr().unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let bytes_sent = Arc::new(Mutex::new(Vec::new()));
        let stopping = Arc::new(AtomicBool::new(false));
        let answering = {
            let asked = Arc::clone(&asked);
            let bytes_sent = Arc::clone(&bytes_sent);
            let stopping = Arc::clone(&stopping);
            std::thread::spawn(move || {
                accept_loop(&listener, &stopping, |connection| {
                    answer_script(connection, &response, &asked, &bytes_sent, &stopping);
                });
            })
        };
        ScriptServer {
            address,
            asked,
            bytes_sent,
            stopping,
            answering: Some(answering),
        }
    }

    pub fn url(&self) -> String {
        format!("http://{}{UNIX_SCRIPT}", self.address)
    }

    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    /// The body byte counts successfully written and flushed for each handled request.
    pub fn bytes_sent(&self) -> Vec<usize> {
        self.bytes_sent.lock().unwrap().clone()
    }
}

impl Drop for ScriptServer {
    fn drop(&mut self) {
        stop_listener(self.address, &self.stopping, &mut self.answering);
    }
}

fn accept_loop(listener: &TcpListener, stopping: &AtomicBool, mut handle: impl FnMut(TcpStream)) {
    while !stopping.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((connection, _)) => {
                if stopping.load(Ordering::SeqCst) {
                    break;
                }
                // Keep accepted connections non-blocking on every OS: Windows Winsock
                // `SO_SNDTIMEO` leaves a socket indeterminate after a timeout, whereas
                // non-blocking `WouldBlock` retries cleanly without corrupting the stream.
                if connection.set_nonblocking(true).is_ok() {
                    handle(connection);
                }
            }
            // Retry on WouldBlock and transient errors such as temporary fd exhaustion
            // (`EMFILE`/`ENFILE`) or `EINTR`; only `stopping` terminates the loop.
            Err(_) => {
                std::thread::sleep(POLL_STOP);
            }
        }
    }
}

fn stop_listener(
    address: SocketAddr,
    stopping: &AtomicBool,
    answering: &mut Option<JoinHandle<()>>,
) {
    stopping.store(true, Ordering::SeqCst);
    // Best-effort wake-up so normal teardown does not wait for the poll interval; the
    // non-blocking accept loop and non-blocking I/O guarantee the thread still exits
    // and joins even under fd exhaustion or a stalled client.
    let _ = TcpStream::connect(address);
    if let Some(handle) = answering.take() {
        let _ = handle.join();
    }
}

/// Writes `bytes` to a non-blocking `connection`, checking `stopping` on `WouldBlock` so
/// `Drop` never blocks on a stalled reader, and returns the exact number of bytes written.
fn write_stoppable(connection: &mut TcpStream, mut bytes: &[u8], stopping: &AtomicBool) -> usize {
    let deadline = Instant::now() + PATIENCE;
    let mut written = 0;
    while !bytes.is_empty() && !stopping.load(Ordering::SeqCst) {
        // Bounded chunks keep `stopping` responsive and prevent macOS XNU `sosend` from
        // discarding a partial byte count when a peer resets mid-write of a multi-MiB buffer.
        let chunk = &bytes[..bytes.len().min(16 * 1024)];
        match connection.write(chunk) {
            Ok(0) => break,
            Ok(count) => {
                written += count;
                bytes = &bytes[count..];
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(POLL_STOP);
            }
            Err(_) => break,
        }
    }
    written
}

fn answer_script(
    mut connection: TcpStream,
    response: &ScriptResponse,
    asked: &Mutex<Vec<String>>,
    bytes_sent: &Mutex<Vec<usize>>,
    stopping: &AtomicBool,
) {
    let Some(request) = request_line(&mut connection, stopping) else {
        return;
    };
    asked.lock().unwrap().push(request.clone());
    let mut words = request.split(' ');
    let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let is_script = matches!(method, "GET" | "HEAD") && target == UNIX_SCRIPT;
    let (status, advertised_len, body): (&str, usize, &[u8]) = if !is_script {
        ("404 Not Found", 10, b"not found\n")
    } else {
        match response {
            ScriptResponse::NotFound => ("404 Not Found", 10, b"not found\n"),
            ScriptResponse::ServerError => ("500 Internal Server Error", 6, b"error\n"),
            ScriptResponse::Ok(bytes) => ("200 OK", bytes.len(), bytes.as_slice()),
            ScriptResponse::Interrupted { bytes, missing } => {
                ("200 OK", bytes.len() + missing, bytes.as_slice())
            }
        }
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {advertised_len}\r\nConnection: close\r\n\r\n"
    );
    let head_bytes = head.as_bytes();
    let sent = if write_stoppable(&mut connection, head_bytes, stopping) == head_bytes.len()
        && method != "HEAD"
    {
        write_stoppable(&mut connection, body, stopping)
    } else {
        0
    };
    bytes_sent.lock().unwrap().push(sent);
    let _ = connection.shutdown(Shutdown::Write);
}

/// Reads one request's head from `connection` and answers it. A client that sends no
/// whole request line in time, or goes away, gets no answer.
fn answer(
    mut connection: TcpStream,
    address: SocketAddr,
    release: Option<&Release>,
    script: &Mutex<Option<Vec<u8>>>,
    asked: &Mutex<Vec<String>>,
    stopping: &AtomicBool,
) {
    let Some(request) = request_line(&mut connection, stopping) else {
        return;
    };
    asked.lock().unwrap().push(request.clone());
    let mut words = request.split(' ');
    let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let served_script = script.lock().unwrap().clone().filter(|_| target == SCRIPT);
    let (status, location, body) = match (method, served_script, release) {
        ("GET" | "HEAD", Some(script), _) => ("200 OK", None, script),
        ("GET" | "HEAD", None, Some(release)) => route(target, address, release),
        _ => not_found(),
    };
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if let Some(location) = location {
        head.push_str(&format!("Location: {location}\r\n"));
    }
    head.push_str("\r\n");
    let head_bytes = head.as_bytes();
    if write_stoppable(&mut connection, head_bytes, stopping) == head_bytes.len()
        && method != "HEAD"
    {
        let _ = write_stoppable(&mut connection, &body, stopping);
    }
    let _ = connection.shutdown(Shutdown::Write);
}

/// The request line, without its line end, once the whole head has been read from a
/// non-blocking connection; the headers are read and not kept.
fn request_line(connection: &mut TcpStream, stopping: &AtomicBool) -> Option<String> {
    const MAX_HEAD: usize = 64 * 1024;
    let deadline = Instant::now() + PATIENCE;
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while !stopping.load(Ordering::SeqCst) {
        match connection.read(&mut chunk) {
            Ok(0) => return None,
            Ok(count) => {
                head.extend_from_slice(&chunk[..count]);
                if head.windows(4).any(|w| w == b"\r\n\r\n")
                    || head.windows(2).any(|w| w == b"\n\n")
                {
                    let end = head.iter().position(|&b| b == b'\n')?;
                    let line = std::str::from_utf8(&head[..end]).ok()?;
                    return Some(line.trim_end().to_owned());
                }
                if head.len() >= MAX_HEAD {
                    return None;
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(POLL_STOP);
            }
            Err(_) => return None,
        }
    }
    None
}

/// The status, the redirect's location, and the body for `target` on a site serving
/// `release`.
fn route(
    target: &str,
    address: SocketAddr,
    release: &Release,
) -> (&'static str, Option<String>, Vec<u8>) {
    let tag = &release.tag;
    let Some(page) = target.strip_prefix(BASE) else {
        return not_found();
    };
    if page == "/latest" {
        let location = format!("http://{address}{BASE}/tag/{tag}");
        return ("302 Found", Some(location), Vec::new());
    }
    if page == format!("/tag/{tag}") {
        return ("200 OK", None, format!("the release {tag}\n").into_bytes());
    }
    let served = page
        .strip_prefix(&format!("/download/{tag}/"))
        .and_then(|name| release.files.iter().find(|(served, _)| served == name));
    match served {
        Some((_, bytes)) => ("200 OK", None, bytes.clone()),
        None => not_found(),
    }
}

fn not_found() -> (&'static str, Option<String>, Vec<u8>) {
    ("404 Not Found", None, b"not found\n".to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dropping a server while a client has stopped reading a large response finishes promptly
    /// instead of hanging in `Drop`, and a client that closes mid-body leaves a non-zero
    /// `bytes_sent()` count.
    #[test]
    fn script_server_drops_promptly_on_stalled_reader_and_counts_partial_writes() {
        let large = vec![b'x'; 8 * 1024 * 1024];
        let server = ScriptServer::serving(ScriptResponse::Ok(large));
        let mut client = TcpStream::connect(server.address).unwrap();
        client
            .write_all(b"GET /install.sh HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut buf = [0u8; 64];
        let read = client.read(&mut buf).unwrap();
        assert!(read > 0);
        let started = Instant::now();
        drop(server);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "ScriptServer::drop blocked for {:?}",
            started.elapsed()
        );
        drop(client);

        let partial = ScriptServer::serving(ScriptResponse::Ok(vec![b'y'; 4 * 1024 * 1024]));
        let mut reader = TcpStream::connect(partial.address).unwrap();
        reader
            .write_all(b"GET /install.sh HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut head = [0u8; 4096];
        reader.read_exact(&mut head).unwrap();
        drop(reader);
        // Wait for the server thread to finish recording the closed connection before checking.
        let mut control = TcpStream::connect(partial.address).unwrap();
        control
            .write_all(b"GET /other HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut drain = Vec::new();
        let _ = control.read_to_end(&mut drain);
        let sent = partial.bytes_sent();
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert!(sent[0] > 0, "expected partial bytes recorded, got {sent:?}");
        assert_eq!(sent[1], 10, "{sent:?}");
    }
}
