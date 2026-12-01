//! A loopback HTTP server that answers from a script, for tests of the real transport.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// How long the server waits on a client that has stopped talking.
const CLIENT_PATIENCE: Duration = Duration::from_secs(10);

/// One request the server read. Header names are lower-cased.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Received {
    /// The value of the first header called `name`, which is given in lower case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

struct Scripted {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

#[derive(Default)]
struct State {
    queue: VecDeque<Scripted>,
    received: Vec<Received>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Listens on `127.0.0.1` at a free port. It reads one request per connection, answers it with
/// the next queued response and `Connection: close`, and answers 500 `nothing scripted` when the
/// queue is empty. Dropping it stops the listener, so its address then refuses connections.
#[derive(Debug)]
pub struct LoopbackServer {
    address: SocketAddr,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "State({} queued)", self.queue.len())
    }
}

impl LoopbackServer {
    /// Starts listening on a free port.
    pub fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let address = listener.local_addr()?;
        let state = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let state = Arc::clone(&state);
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || serve(&listener, &state, &stop))
        };
        Ok(Self {
            address,
            state,
            stop,
            worker: Some(worker),
        })
    }

    /// `http://127.0.0.1:<port>`.
    #[must_use]
    pub fn endpoint(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Queues the answer to the next request.
    pub fn then(&self, status: u16, headers: &[(&str, &str)], body: &[u8]) {
        lock(&self.state).queue.push_back(Scripted {
            status,
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
                .collect(),
            body: body.to_vec(),
        });
    }

    /// Every request read so far, in order.
    #[must_use]
    pub fn received(&self) -> Vec<Received> {
        lock(&self.state).received.clone()
    }
}

impl Drop for LoopbackServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // A connection wakes the listener so it sees the flag.
        drop(TcpStream::connect(self.address));
        if let Some(worker) = self.worker.take() {
            drop(worker.join());
        }
    }
}

/// An address on 127.0.0.1 where nothing listens, which no other test can take while it lives.
///
/// It holds both ends of a live connection and gives the client end's port: the OS never gives
/// a port held by a live connection to another `bind(:0)`, and nothing listens there, so a
/// connection to it is refused (on Windows after its SYN retries, about 2 s). A dropped
/// [`LoopbackServer`]'s port, by contrast, is free for the next test that binds one.
#[derive(Debug)]
pub struct ClosedPort {
    address: SocketAddr,
    _held: (TcpStream, TcpStream),
}

impl ClosedPort {
    /// Takes a port by connecting to a listener of its own, then drops the listener.
    pub fn new() -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let client = TcpStream::connect(listener.local_addr()?)?;
        let (server, _) = listener.accept()?;
        drop(listener);
        Ok(Self {
            address: client.local_addr()?,
            _held: (client, server),
        })
    }

    /// `http://127.0.0.1:<port>`.
    #[must_use]
    pub fn endpoint(&self) -> String {
        format!("http://{}", self.address)
    }
}

fn serve(listener: &TcpListener, state: &Mutex<State>, stop: &AtomicBool) {
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        if let Ok(stream) = stream {
            drop(answer(stream, state));
        }
    }
}

fn answer(mut stream: TcpStream, state: &Mutex<State>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(CLIENT_PATIENCE))?;
    stream.set_write_timeout(Some(CLIENT_PATIENCE))?;
    let Some(request) = read_request(&stream)? else {
        return Ok(());
    };
    let scripted = {
        let mut state = lock(state);
        state.received.push(request);
        state.queue.pop_front()
    };
    let scripted = scripted.unwrap_or_else(|| Scripted {
        status: 500,
        headers: Vec::new(),
        body: b"nothing scripted".to_vec(),
    });
    let mut head = format!("HTTP/1.1 {} Scripted\r\n", scripted.status);
    for (name, value) in &scripted.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        scripted.body.len()
    ));
    stream.write_all(head.as_bytes())?;
    stream.write_all(&scripted.body)?;
    stream.flush()?;
    stream.shutdown(Shutdown::Write)
}

/// Reads one request, or `None` when the client sent nothing (the wake-up connection).
fn read_request(stream: &TcpStream) -> std::io::Result<Option<Received>> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or_default().to_string();
    let mut headers = Vec::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse::<u64>().ok())
        .unwrap_or(0);
    let mut body = Vec::new();
    reader.take(length).read_to_end(&mut body)?;
    Ok(Some(Received {
        method,
        target,
        headers,
        body,
    }))
}

#[cfg(test)]
#[path = "loopback_test.rs"]
mod tests;
