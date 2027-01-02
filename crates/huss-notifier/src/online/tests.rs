use super::{Beat, Heartbeat, Retries, Shown, Timing, follow};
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
    follow_with(address, &TIMING)
}

fn follow_with(address: SocketAddr, timing: &'static Timing) -> Receiver<Option<u32>> {
    let (sender, counts) = mpsc::channel();
    thread::spawn(move || {
        follow(
            &format!("ws://{address}/online"),
            &KEY,
            timing,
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
    // A test server that answers late must not count as gone.
    const PATIENT: Timing = Timing {
        answer_within: EVENT_WITHIN,
        ..TIMING
    };
    let (listener, address) = listener();
    let counts = follow_with(address, &PATIENT);
    let (mut socket, _) = accept(&listener);
    socket
        .get_ref()
        .set_read_timeout(Some(EVENT_WITHIN))
        .expect("a read timeout");
    socket.send(Message::text("12")).expect("a count");
    let (mut pings, mut still_here) = (0, 0);
    while pings < 5 || still_here < 2 {
        match socket.read().expect("a ping") {
            Message::Ping(_) => pings += 1,
            message => {
                assert_eq!(message, Message::text("ping"));
                still_here += 1;
            }
        }
        socket.flush().expect("a pong");
    }
    assert_eq!(next(&counts), Some(12));
    assert!(counts.try_recv().is_err());
}

#[test]
fn pings_on_time_and_an_unanswered_ping_counts_as_gone() {
    let start = Instant::now();
    let mut heartbeat = Heartbeat::new(start, &TIMING);
    let ping = start + TIMING.ping_every;
    assert_eq!(heartbeat.next(start, &TIMING), Beat::WaitUntil(ping));
    assert_eq!(heartbeat.next(ping, &TIMING), Beat::Ping);
    let next_ping = ping + TIMING.ping_every;
    assert_eq!(heartbeat.next(ping, &TIMING), Beat::WaitUntil(next_ping));
    let still_here = start + TIMING.still_here_every;
    heartbeat.answered();
    assert_eq!(heartbeat.next(still_here, &TIMING), Beat::Ping);
    assert_eq!(heartbeat.next(still_here, &TIMING), Beat::StillHere);
    let answer_by = still_here + TIMING.answer_within;
    assert_eq!(heartbeat.next(answer_by, &TIMING), Beat::Gone);
}

#[test]
fn a_connection_lost_for_less_than_a_blip_keeps_its_count() {
    let start = Instant::now();
    let during = start + TIMING.blip / 2;
    let after = start + TIMING.blip;
    let mut back = Shown::default();
    back.receive(Some(5), start, TIMING.blip);
    back.receive(None, start, TIMING.blip);
    back.receive(Some(5), during, TIMING.blip);
    back.receive_nothing_until(after);
    assert_eq!(back.count, Some(5));
    let mut gone = Shown::default();
    gone.receive(Some(5), start, TIMING.blip);
    gone.receive(None, start, TIMING.blip);
    gone.receive(None, during, TIMING.blip);
    gone.receive_nothing_until(during);
    assert_eq!(gone.count, Some(5), "during the blip");
    gone.receive_nothing_until(after);
    assert_eq!(gone.count, None);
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
    assert_eq!(next(&counts), None);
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
    let mut retries = Retries::default();
    assert!(retries.next_wait(&TIMING) <= TIMING.first_wait);
    for _ in 0..6 {
        retries.connected_for(TIMING.stable_after / 2, &TIMING);
        retries.next_wait(&TIMING);
    }
    assert!(retries.next_wait(&TIMING) >= TIMING.longest_wait / 2);
    retries.connected_for(TIMING.stable_after, &TIMING);
    assert!(retries.next_wait(&TIMING) <= TIMING.first_wait);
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
fn shows_nothing_while_a_connection_attempt_hangs() {
    // Far longer than a test waits for an event.
    const HANGS: Timing = Timing {
        connect_within: Duration::from_mins(10),
        ..TIMING
    };
    let (listener, address) = listener();
    let counts = follow_with(address, &HANGS);
    let (mut socket, _) = accept(&listener);
    socket.send(Message::text("9")).expect("a count");
    assert_eq!(next(&counts), Some(9));
    drop(socket);
    let _hanging = listener.accept().expect("a connection that never upgrades");
    assert_eq!(next(&counts), None);
}
