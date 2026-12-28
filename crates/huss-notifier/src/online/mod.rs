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
    let mut shown = None;
    let mut unknown_at: Option<Instant> = None;
    loop {
        let update = match unknown_at {
            Some(at) => updates.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => updates.recv().map_err(RecvTimeoutError::from),
        };
        let count = match update {
            Ok(Some(count)) => Some(count),
            Ok(None) => {
                unknown_at.get_or_insert(Instant::now() + blip);
                continue;
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        unknown_at = None;
        if shown != count {
            shown = count;
            on_count(count);
        }
    }
}

fn keep_connected(endpoint: &str, key: &Key, timing: &Timing, updates: &Sender<Option<u32>>) -> ! {
    let mut failures = 0;
    loop {
        if let Some(mut socket) = connect(endpoint, key, timing.connect_within) {
            let connected_at = Instant::now();
            listen(&mut socket, timing, updates);
            let _ = updates.send(None);
            if connected_at.elapsed() >= timing.stable_after {
                failures = 0;
            }
        }
        thread::sleep(wait_before_retry(timing, failures));
        failures += 1;
    }
}

fn wait_before_retry(timing: &Timing, failures: u32) -> Duration {
    let longest = timing
        .first_wait
        .saturating_mul(2_u32.saturating_pow(failures))
        .min(timing.longest_wait);
    longest.mul_f64(rand::rng().random_range(0.5..=1.0))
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

fn listen(socket: &mut Socket, timing: &Timing, updates: &Sender<Option<u32>>) {
    let mut ping_at = Instant::now() + timing.ping_every;
    let mut still_here_at = Instant::now() + timing.still_here_every;
    let mut answer_by = None;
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
        if answer_by.is_some_and(|by| now >= by) {
            return;
        }
        if now >= ping_at {
            if socket.send(Message::Ping(Vec::new().into())).is_err() {
                return;
            }
            ping_at = now + timing.ping_every;
            answer_by.get_or_insert(now + timing.answer_within);
        }
        if now >= still_here_at {
            if socket.send(Message::text("ping")).is_err() {
                return;
            }
            still_here_at = now + timing.still_here_every;
        }
        let wake = answer_by.map_or(ping_at, |by: Instant| by.min(ping_at));
        let timeout = wake
            .min(still_here_at)
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1));
        if tcp(socket)
            .and_then(|stream| stream.set_read_timeout(Some(timeout)).ok())
            .is_none()
        {
            return;
        }
        match socket.read() {
            Ok(Message::Pong(_)) => answer_by = None,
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
