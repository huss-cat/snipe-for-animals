use super::key::Key;
use super::report::{Clock, Ending, GIVE_UP_AFTER, Reporter};
use super::signature::sign;
use crate::spawns::Spawn;
use std::cell::Cell;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const KEY: Key = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
];
const BODY: &str = r#"{"rarity":"Ascended","animal":"Blizzard Dragon","zone":"Subzero"}"#;

struct Request {
    line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> &str {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map_or("", |(_, value)| value)
    }
}

fn serve(statuses: Vec<u16>) -> (String, Receiver<Request>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let endpoint = format!(
        "http://{}/spawns",
        listener.local_addr().expect("an address")
    );
    let (requests, received) = mpsc::channel();
    thread::spawn(move || {
        for status in statuses {
            let (mut connection, _) = listener.accept().expect("a connection");
            let mut reader = BufReader::new(connection.try_clone().expect("a clone"));
            let mut line = String::new();
            reader.read_line(&mut line).expect("a request line");
            let mut headers = Vec::new();
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).expect("a header");
                let Some((name, value)) = header.trim_end().split_once(": ") else {
                    break;
                };
                headers.push((name.to_owned(), value.to_owned()));
            }
            let mut request = Request {
                line: line.trim_end().to_owned(),
                headers,
                body: Vec::new(),
            };
            let length = request.header("Content-Length").parse().expect("a length");
            request.body = vec![0; length];
            reader.read_exact(&mut request.body).expect("a body");
            let _ = requests.send(request);
            write!(
                connection,
                "HTTP/1.1 {status} Status\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .expect("a response");
        }
    });
    (endpoint, received)
}

struct FakeClock {
    now: Cell<Instant>,
}

impl Clock for &FakeClock {
    fn now(&self) -> Instant {
        self.now.get()
    }

    fn pause(&self, duration: Duration) {
        self.now.set(self.now.get() + duration);
    }
}

fn blizzard_dragon() -> Spawn {
    Spawn {
        rarity: "Ascended".to_owned(),
        animal: "Blizzard Dragon".to_owned(),
        zone: "Subzero".to_owned(),
    }
}

fn report(statuses: Vec<u16>) -> (Ending, Vec<Request>, Duration) {
    let (endpoint, received) = serve(statuses);
    let read_at = Instant::now();
    let clock = FakeClock {
        now: Cell::new(read_at),
    };
    let ending = Reporter::new(&endpoint, KEY, &clock).report(&blizzard_dragon(), read_at);
    (
        ending,
        received.try_iter().collect(),
        clock.now.get() - read_at,
    )
}

#[test]
fn signs_the_time_and_body() {
    assert_eq!(
        sign(&KEY, 1_798_000_000, BODY.as_bytes()),
        "a91514d198776f475419c40bd8cf4a97dcea5743cfecc004565a2a323c235afa"
    );
}

#[test]
fn posts_the_signed_spawn_as_json() {
    let (ending, requests, _) = report(vec![202]);
    assert_eq!(ending, Ending::Accepted);
    let [request] = requests.as_slice() else {
        panic!("one request, got {}", requests.len());
    };
    assert_eq!(request.line, "POST /spawns HTTP/1.1");
    assert_eq!(request.header("Content-Type"), "application/json");
    assert_eq!(request.body, BODY.as_bytes());
    let unix_seconds = request.header("X-Huss-Time").parse().expect("a time");
    assert_eq!(
        request.header("X-Huss-Signature"),
        sign(&KEY, unix_seconds, &request.body)
    );
}

#[test]
fn sends_again_after_a_server_error() {
    let (ending, requests, _) = report(vec![503, 202]);
    assert_eq!(ending, Ending::Accepted);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].body, requests[1].body);
}

#[test]
fn never_resends_a_malformed_report() {
    let (ending, requests, _) = report(vec![400, 202]);
    assert_eq!(ending, Ending::Refused { status: 400 });
    assert_eq!(requests.len(), 1);
}

#[test]
fn gives_up_at_the_deadline() {
    let (ending, requests, waited) = report(vec![503; 100]);
    assert!(matches!(ending, Ending::GaveUp { .. }), "{ending:?}");
    assert!(requests.len() > 1);
    assert_eq!(waited, GIVE_UP_AFTER);
}
