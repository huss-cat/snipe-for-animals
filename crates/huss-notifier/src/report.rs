use super::key::Key;
use super::signature::{sign, unix_seconds};
use crate::spawns::Spawn;
use serde::Serialize;
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const GIVE_UP_AFTER: Duration = Duration::from_secs(15);
const RETRY_PAUSE: Duration = Duration::from_secs(1);

pub trait Clock {
    fn now(&self) -> Instant;
    fn pause(&self, duration: Duration);
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn pause(&self, duration: Duration) {
        thread::sleep(duration);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Ending {
    First,
    Accepted,
    Refused { status: u16 },
    GaveUp { last_failure: String },
}

#[derive(Serialize)]
struct Body<'a> {
    rarity: &'a str,
    animal: &'a str,
    zone: &'a str,
}

pub(crate) fn agent() -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .build()
        .into()
}

struct Answer {
    status: u16,
    first: bool,
}

pub struct Reporter<C> {
    endpoint: String,
    key: Key,
    agent: Agent,
    clock: C,
}

impl<C: Clock> Reporter<C> {
    pub fn new(endpoint: &str, key: Key, clock: C) -> Self {
        Self {
            endpoint: endpoint.to_owned(),
            key,
            agent: agent(),
            clock,
        }
    }

    pub fn report(&self, spawn: &Spawn, read_at: Instant) -> Ending {
        let deadline = read_at + GIVE_UP_AFTER;
        let body = serde_json::to_vec(&Body {
            rarity: &spawn.rarity,
            animal: &spawn.animal,
            zone: &spawn.zone,
        })
        .expect("strings serialize to JSON");
        let unix_seconds = unix_seconds();
        let signature = sign(&self.key, unix_seconds, &body);
        let mut last_failure = String::from("no time left to send");
        while let Some(left) = self.time_left(deadline) {
            last_failure = match self.send(&body, unix_seconds, &signature, left) {
                Ok(Answer {
                    status: 200..300,
                    first,
                }) => {
                    return if first {
                        Ending::First
                    } else {
                        Ending::Accepted
                    };
                }
                Ok(Answer {
                    status: status @ (429 | 500..),
                    ..
                }) => format!("status {status}"),
                Ok(Answer { status, .. }) => return Ending::Refused { status },
                Err(error) => error.to_string(),
            };
            if let Some(left) = self.time_left(deadline) {
                self.clock.pause(RETRY_PAUSE.min(left));
            }
        }
        Ending::GaveUp { last_failure }
    }

    fn time_left(&self, deadline: Instant) -> Option<Duration> {
        deadline
            .checked_duration_since(self.clock.now())
            .filter(|left| !left.is_zero())
    }

    fn send(
        &self,
        body: &[u8],
        unix_seconds: u64,
        signature: &str,
        timeout: Duration,
    ) -> Result<Answer, ureq::Error> {
        let response = self
            .agent
            .post(&self.endpoint)
            .config()
            .timeout_global(Some(timeout))
            .build()
            .header("Content-Type", "application/json")
            .header("X-Huss-Time", unix_seconds.to_string())
            .header("X-Huss-Signature", signature)
            .send(body)?;
        Ok(Answer {
            status: response.status().as_u16(),
            first: response.headers().contains_key("x-huss-first"),
        })
    }
}
