#[cfg(test)]
mod tests;

use crate::key::Key;
use crate::signature::{sign, unix_seconds};
use rand::RngExt;
use std::io::ErrorKind;
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

pub struct Timing {
    pub ping_every: Duration,
    pub answer_within: Duration,
    pub still_here_every: Duration,
    pub connect_within: Duration,
    pub blip: Duration,
    pub stable_after: Duration,
    pub first_wait: Duration,
    pub longest_wait: Duration,
}

pub const TIMING: Timing = Timing {
    ping_every: Duration::from_secs(30),
    answer_within: Duration::from_secs(10),
    still_here_every: Duration::from_mins(5),
    connect_within: Duration::from_secs(10),
    blip: Duration::from_secs(15),
    stable_after: Duration::from_mins(1),
    first_wait: Duration::from_secs(1),
    longest_wait: Duration::from_mins(2),
};

pub fn follow(
    endpoint: &str,
    key: &Key,
    timing: &Timing,
    on_count: impl Fn(Option<u32>) + Send + 'static,
) -> ! {
    let (updates, received) = mpsc::channel();
    let blip = timing.blip;
    thread::spawn(move || show_counts(&received, blip, on_count));
    keep_connected(endpoint, key, timing, &updates)
}

fn show_counts(updates: &Receiver<Option<u32>>, blip: Duration, on_count: impl Fn(Option<u32>)) {
    let mut shown = Shown::default();
    loop {
        let update = match shown.unknown_at {
            Some(at) => updates.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => updates.recv().map_err(RecvTimeoutError::from),
        };
        let now = Instant::now();
        let changed = match update {
            Ok(update) => shown.receive(update, now, blip),
            Err(RecvTimeoutError::Timeout) => shown.receive_nothing_until(now),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if changed {
            on_count(shown.count);
        }
    }
}

// A lost connection shows no count only once it has stayed lost for a blip.
#[derive(Default)]
struct Shown {
    count: Option<u32>,
    unknown_at: Option<Instant>,
}

impl Shown {
    // Whether the count to show changed. `update` is a count, or None when the connection was lost.
    fn receive(&mut self, update: Option<u32>, now: Instant, blip: Duration) -> bool {
        let Some(count) = update else {
            self.unknown_at.get_or_insert(now + blip);
            return false;
        };
        self.show(Some(count))
    }

    fn receive_nothing_until(&mut self, now: Instant) -> bool {
        self.unknown_at.is_some_and(|at| now >= at) && self.show(None)
    }

    fn show(&mut self, count: Option<u32>) -> bool {
        self.unknown_at = None;
        let changed = self.count != count;
        self.count = count;
        changed
    }
}

fn keep_connected(endpoint: &str, key: &Key, timing: &Timing, updates: &Sender<Option<u32>>) -> ! {
    let mut retries = Retries::default();
    loop {
        if let Some(mut socket) = connect(endpoint, key, timing.connect_within) {
            let connected_at = Instant::now();
            listen(&mut socket, timing, updates);
            let _ = updates.send(None);
            retries.connected_for(connected_at.elapsed(), timing);
        }
        thread::sleep(retries.next_wait(timing));
    }
}

// Each quick drop waits longer before the next try. A steady connection starts over.
#[derive(Default)]
struct Retries {
    failures: u32,
}

impl Retries {
    fn connected_for(&mut self, connected: Duration, timing: &Timing) {
        if connected >= timing.stable_after {
            self.failures = 0;
        }
    }

    fn next_wait(&mut self, timing: &Timing) -> Duration {
        let longest = timing
            .first_wait
            .saturating_mul(2_u32.saturating_pow(self.failures))
            .min(timing.longest_wait);
        self.failures += 1;
        longest.mul_f64(rand::rng().random_range(0.5..=1.0))
    }
}

fn connect(endpoint: &str, key: &Key, within: Duration) -> Option<Socket> {
    let deadline = Instant::now() + within;
    let mut request = endpoint.into_client_request().ok()?;
    let unix_seconds = unix_seconds();
    let signature = HeaderValue::from_str(&sign(key, unix_seconds, b"")).ok()?;
    request
        .headers_mut()
        .insert("X-Huss-Time", unix_seconds.into());
    request.headers_mut().insert("X-Huss-Signature", signature);
    let uri = request.uri();
    let port = uri
        .port_u16()
        .unwrap_or(if uri.scheme_str() == Some("wss") {
            443
        } else {
            80
        });
    let stream = (uri.host()?, port)
        .to_socket_addrs()
        .ok()?
        .find_map(|address| {
            let left = deadline.checked_duration_since(Instant::now())?;
            TcpStream::connect_timeout(&address, left).ok()
        })?;
    let watched = stream.try_clone().ok()?;
    let (finished, attempt) = mpsc::channel::<()>();
    thread::spawn(move || {
        let left = deadline.saturating_duration_since(Instant::now());
        if attempt.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
            let _ = watched.shutdown(Shutdown::Both);
        }
    });
    let upgraded = tungstenite::client_tls(request, stream);
    drop(finished);
    upgraded.ok().map(|(socket, _)| socket)
}

// When to ping, to tell the server that Huss is still here, and by when a ping must be answered.
struct Heartbeat {
    ping_at: Instant,
    still_here_at: Instant,
    answer_by: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
enum Beat {
    Ping,
    StillHere,
    Gone,
    WaitUntil(Instant),
}

impl Heartbeat {
    fn new(now: Instant, timing: &Timing) -> Self {
        Self {
            ping_at: now + timing.ping_every,
            still_here_at: now + timing.still_here_every,
            answer_by: None,
        }
    }

    fn next(&mut self, now: Instant, timing: &Timing) -> Beat {
        if self.answer_by.is_some_and(|by| now >= by) {
            return Beat::Gone;
        }
        if now >= self.ping_at {
            self.ping_at = now + timing.ping_every;
            self.answer_by.get_or_insert(now + timing.answer_within);
            return Beat::Ping;
        }
        if now >= self.still_here_at {
            self.still_here_at = now + timing.still_here_every;
            return Beat::StillHere;
        }
        let wake = self
            .answer_by
            .map_or(self.ping_at, |by| by.min(self.ping_at));
        Beat::WaitUntil(wake.min(self.still_here_at))
    }

    fn answered(&mut self) {
        self.answer_by = None;
    }
}

fn listen(socket: &mut Socket, timing: &Timing, updates: &Sender<Option<u32>>) {
    let mut heartbeat = Heartbeat::new(Instant::now(), timing);
    let set_write_timeout =
        |stream: &TcpStream| stream.set_write_timeout(Some(timing.answer_within));
    if tcp(socket)
        .and_then(|stream| set_write_timeout(stream).ok())
        .is_none()
    {
        return;
    }
    loop {
        let now = Instant::now();
        let wake = loop {
            let message = match heartbeat.next(now, timing) {
                Beat::Gone => return,
                Beat::Ping => Message::Ping(Vec::new().into()),
                Beat::StillHere => Message::text("ping"),
                Beat::WaitUntil(wake) => break wake,
            };
            if socket.send(message).is_err() {
                return;
            }
        };
        let timeout = wake
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1));
        if tcp(socket)
            .and_then(|stream| stream.set_read_timeout(Some(timeout)).ok())
            .is_none()
        {
            return;
        }
        match socket.read() {
            Ok(Message::Pong(_)) => heartbeat.answered(),
            Ok(Message::Text(text)) => {
                if let Ok(count) = text.parse() {
                    let _ = updates.send(Some(count));
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
    }
}

fn tcp(socket: &Socket) -> Option<&TcpStream> {
    match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => Some(stream),
        MaybeTlsStream::NativeTls(stream) => Some(stream.get_ref()),
        _ => None,
    }
}
