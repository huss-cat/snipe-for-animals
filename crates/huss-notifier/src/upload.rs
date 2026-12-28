use crate::key::{Key, REPORT_KEY};
use crate::report::agent;
use crate::signature::{sign, unix_seconds};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde::Serialize;
use std::time::Duration;
use ureq::Agent;

const UPLOADS: &str = "https://api.huss.cat/uploads";
const TIMEOUT: Duration = Duration::from_mins(5);
const LONGEST_MESSAGE: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upload {
    Error,
    Spawn,
}

impl Upload {
    fn path(self) -> &'static str {
        match self {
            Self::Error => "errors",
            Self::Spawn => "spawns",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Details {
    pub message: String,
    pub feature: Option<String>,
    pub huss: String,
    pub windows: Option<String>,
    pub roblox: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Accepted,
    Refused,
    Failed,
}

pub struct Uploader {
    endpoint: String,
    key: Key,
    agent: Agent,
}

impl Uploader {
    pub fn new() -> Option<Self> {
        REPORT_KEY.map(|key| Self::to(UPLOADS, key))
    }

    pub(crate) fn to(endpoint: &str, key: Key) -> Self {
        Self {
            endpoint: endpoint.to_owned(),
            key,
            agent: agent(),
        }
    }

    #[expect(
        clippy::missing_panics_doc,
        reason = "strings always serialize to JSON"
    )]
    pub fn upload(&self, upload: Upload, details: &Details, file: &[u8]) -> Answer {
        let details = Details {
            message: shortened(&details.message),
            ..details.clone()
        };
        let json = serde_json::to_vec(&details).expect("strings serialize to JSON");
        let details = BASE64_STANDARD.encode(json);
        let unix_seconds = unix_seconds();
        let response = self
            .agent
            .post(format!("{}/{}", self.endpoint, upload.path()))
            .config()
            .timeout_global(Some(TIMEOUT))
            .build()
            .header("Content-Type", "application/octet-stream")
            .header("X-Huss-Time", unix_seconds.to_string())
            .header(
                "X-Huss-Signature",
                sign(&self.key, unix_seconds, details.as_bytes()),
            )
            .header("X-Huss-Details", details)
            .send(file);
        match response.map(|response| response.status().as_u16()) {
            Ok(200..300) => Answer::Accepted,
            Ok(400..500) => Answer::Refused,
            _ => Answer::Failed,
        }
    }
}

fn shortened(message: &str) -> String {
    let mut length = 0;
    message
        .chars()
        .take_while(|character| {
            length += character.len_utf16();
            length <= LONGEST_MESSAGE
        })
        .collect()
}
