use super::{Timing, follow};
use crate::key::Key;
use crate::signature::sign;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{Request, Response};
use tungstenite::http::HeaderName;
use tungstenite::{Message, WebSocket};

const KEY: Key = [7; 32];
const TIMING: Timing = Timing {
    ping_every: Duration::from_millis(50),
    answer_within: Duration::from_millis(100),
    still_here_every: Duration::from_millis(200),
    connect_within: Duration::from_secs(1),
    blip: Duration::from_millis(300),
    stable_after: Duration::from_secs(1),
    first_wait: Duration::from_millis(10),
    longest_wait: Duration::from_millis(200),
};
const EVENT_WITHIN: Duration = Duration::from_secs(5);

fn follow_in_background(address: SocketAddr) -> Receiver<Option<u32>> {
    let (sender, counts) = mpsc::channel();
    thread::spawn(move || {
        follow(
            &format!("ws://{address}/online"),
            &KEY,
            &TIMING,
            move |count| {
                let _ = sender.send(count);
            },
        )
    });
    counts
}

fn accept(listener: &TcpListener) -> (WebSocket<TcpStream>, Request) {
    let (stream, _) = listener.accept().expect("a connection");
    let mut upgrade = None;
    let socket = tungstenite::accept_hdr(stream, |request: &Request, response: Response| {
        upgrade = Some(request.clone());
        Ok(response)
    })
    .expect("a WebSocket upgrade");
    (socket, upgrade.expect("the upgrade request"))
}

fn next(counts: &Receiver<Option<u32>>) -> Option<u32> {
    counts.recv_timeout(EVENT_WITHIN).expect("an event")
}

fn listener() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = listener.local_addr().expect("an address");
    (listener, address)
}

#[test]
fn signs_the_upgrade_and_sends_nothing_about_the_app() {
    let (listener, address) = listener();
    let _counts = follow_in_background(address);
    let (_socket, request) = accept(&listener);
    assert_eq!(request.uri().path(), "/online");
    let header = |name| request.headers()[name].to_str().expect("text");
    let unix_seconds = header("x-huss-time").parse().expect("a time");
    assert_eq!(header("x-huss-signature"), sign(&KEY, unix_seconds, b""));
    let mut names: Vec<_> = request.headers().keys().map(HeaderName::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "connection",
            "host",
            "sec-websocket-key",
            "sec-websocket-version",
            "upgrade",
            "x-huss-signature",
            "x-huss-time"
        ]
    );
}

#[test]
fn shows_each_new_count_once() {
    let (listener, address) = listener();
    let counts = follow_in_background(address);
    let (mut socket, _) = accept(&listener);
    for count in ["3", "3", "4"] {
        socket.send(Message::text(count)).expect("a count");
    }
    assert_eq!(next(&counts), Some(3));
    assert_eq!(next(&counts), Some(4));
}

#[test]
fn stays_connected_by_sending_only_pings() {
    let (listener, address) = listener();
    let counts = follow_in_background(address);
    let (mut socket, _) = accept(&listener);
    socket.send(Message::text("12")).expect("a count");
    let mut received = Vec::new();
    let until = Instant::now() + TIMING.blip * 2;
    while Instant::now() < until {
        received.push(socket.read().expect("a ping"));
        socket.flush().expect("a pong");
    }
    let pings = received
        .iter()
        .filter(|message| matches!(message, Message::Ping(_)))
        .count();
    let still_here = received
        .iter()
        .filter(|message| **message == Message::text("ping"))
        .count();
    assert_eq!(pings + still_here, received.len(), "{received:?}");
    assert!(pings >= 5 && still_here >= 2, "{received:?}");
    assert_eq!(next(&counts), Some(12));
    assert!(counts.try_recv().is_err());
}

#[test]
fn shows_nothing_while_the_server_is_gone_then_the_new_count() {
    let (listener, address) = listener();
    let counts = follow_in_background(address);
    let (mut socket, _) = accept(&listener);
    socket.send(Message::text("5")).expect("a count");
    assert_eq!(next(&counts), Some(5));
    drop(socket);
    drop(listener);
    let stopped = Instant::now();
    assert_eq!(next(&counts), None);
    assert!(
        stopped.elapsed() >= TIMING.blip / 2,
        "{:?}",
        stopped.elapsed()
    );
    let restarted = TcpListener::bind(address).expect("the same port");
    let (mut socket, _) = accept(&restarted);
    socket.send(Message::text("6")).expect("a count");
    assert_eq!(next(&counts), Some(6));
}

#[test]
fn a_server_that_stops_answering_counts_as_gone() {
    let (listener, address) = listener();
    let counts = follow_in_background(address);
    let (mut socket, _) = accept(&listener);
    socket.send(Message::text("7")).expect("a count");
    assert_eq!(next(&counts), Some(7));
    assert_eq!(next(&counts), None);
}

#[test]
fn waits_longer_after_each_quick_drop_and_starts_over_after_a_steady_connection() {
    let (listener, address) = listener();
    let counts = follow_in_background(address);
    let mut accepted = Vec::new();
    for _ in 0..8 {
        let (mut socket, _) = accept(&listener);
        accepted.push(Instant::now());
        socket.send(Message::text("1")).expect("a count");
    }
    let grown = accepted[7] - accepted[6];
    assert!(grown >= TIMING.longest_wait / 2, "{grown:?}");
    let (mut steady, _) = accept(&listener);
    let steady_until = Instant::now() + TIMING.stable_after + TIMING.ping_every;
    while Instant::now() < steady_until {
        let _ = steady.read();
        let _ = steady.flush();
    }
    drop(steady);
    let dropped = Instant::now();
    let _ = accept(&listener);
    let reset = dropped.elapsed();
    assert!(reset < TIMING.longest_wait / 2, "{reset:?}");
    assert_eq!(next(&counts), Some(1));
}

#[test]
fn only_a_pong_answers_a_ping() {
    let (listener, address) = listener();
    let counts = follow_in_background(address);
    let (mut socket, _) = accept(&listener);
    listener
        .set_nonblocking(true)
        .expect("a nonblocking listener");
    let until = Instant::now() + EVENT_WITHIN;
    let reconnected = loop {
        assert!(Instant::now() < until, "never reconnected");
        let _ = socket.send(Message::text("8"));
        if listener.accept().is_ok() {
            break true;
        }
        thread::sleep(Duration::from_millis(20));
    };
    assert!(reconnected);
    assert_eq!(next(&counts), Some(8));
}

#[test]
fn shows_nothing_on_time_while_a_connection_attempt_hangs() {
    let (listener, address) = listener();
    let counts = follow_in_background(address);
    let (mut socket, _) = accept(&listener);
    socket.send(Message::text("9")).expect("a count");
    assert_eq!(next(&counts), Some(9));
    drop(socket);
    let stopped = Instant::now();
    let _hanging = listener.accept().expect("a connection that never upgrades");
    assert_eq!(next(&counts), None);
    let late_by = stopped.elapsed().saturating_sub(TIMING.blip);
    assert!(late_by < Duration::from_millis(250), "{late_by:?}");
}
