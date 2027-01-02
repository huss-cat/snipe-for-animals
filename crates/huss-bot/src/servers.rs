use rand::seq::IteratorRandom;
use serde::Deserialize;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use ureq::Agent;

const GAME: &str = "roblox://experiences/start?placeId=134649509355224";
const SERVERS: &str = "https://games.roblox.com/v1/games/134649509355224/servers/Public?sortOrder=Asc&excludeFullGames=true&limit=100";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
const TIMEOUT: Duration = Duration::from_secs(5);
const FRESH_FOR: Duration = Duration::from_secs(45);
const CANDIDATES: usize = 10;
const REMEMBERED: usize = 10;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Server {
    id: String,
    playing: u32,
    max_players: u32,
}

#[derive(Deserialize)]
struct Page {
    data: Vec<Server>,
}

pub struct Servers {
    agent: Agent,
    endpoint: String,
    list: Vec<Server>,
    ask_again: Option<Instant>,
    joined: VecDeque<String>,
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            agent: huss_notifier::agent(),
            endpoint: SERVERS.to_owned(),
            list: Vec::new(),
            ask_again: None,
            joined: VecDeque::new(),
        }
    }
}

impl Servers {
    pub fn link(&mut self) -> String {
        if self.ask_again.is_none_or(|at| Instant::now() >= at) {
            self.refresh();
        }
        let Some(id) = self.pick() else {
            return GAME.to_owned();
        };
        let link = format!("{GAME}&gameInstanceId={id}");
        self.joined.truncate(REMEMBERED - 1);
        self.joined.push_front(id);
        link
    }

    fn refresh(&mut self) {
        self.list.clear();
        self.ask_again = None;
        let Ok(mut response) = self
            .agent
            .get(&self.endpoint)
            .config()
            .timeout_global(Some(TIMEOUT))
            .build()
            .header("User-Agent", USER_AGENT)
            .call()
        else {
            return;
        };
        let wait = match response.status().as_u16() {
            200 => {
                let Ok(page) = serde_json::from_reader::<_, Page>(response.body_mut().as_reader())
                else {
                    return;
                };
                self.list = page.data;
                Some(FRESH_FOR)
            }
            429 => response
                .headers()
                .get("retry-after")
                .and_then(|seconds| seconds.to_str().ok()?.parse().ok())
                .map(Duration::from_secs),
            _ => None,
        };
        self.ask_again = wait.and_then(|wait| Instant::now().checked_add(wait));
    }

    fn pick(&self) -> Option<String> {
        self.list
            .iter()
            .filter(|server| {
                server.playing > 0
                    && server.playing < server.max_players
                    && !self.joined.contains(&server.id)
            })
            .take(CANDIDATES)
            .choose(&mut rand::rng())
            .map(|server| server.id.clone())
    }
}
