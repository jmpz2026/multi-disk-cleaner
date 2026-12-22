//! Asks an AI provider what unknown folders are. It sends names, sizes and dates, never file content.
//! An answer is only text for the user: it cannot mark anything as safe or run anything.

mod answer;
mod chat;
mod price;
mod prompt;
pub mod provider;
mod run;

use serde::{Deserialize, Serialize};

pub use chat::{Conversation, Said, Tools, COMPARE, DETAIL, LARGEST, PROPOSE, SEARCH};
pub use price::{estimate, price, Estimate, Price};
pub use provider::{models, Kind, Target};
pub use run::{analyze, cache_key, Cache, Outcome, Watch};

/// Folders of one request.
pub const BATCH: usize = 25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Es,
    En,
}

/// Everything the provider gets to know about one folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Folder {
    pub id: u32,
    pub path: String,
    pub bytes: u64,
    pub files: u32,
    /// Year and month of the newest file.
    pub newest: Option<String>,
    /// Largest file extensions, with their bytes.
    pub types: Vec<(String, u64)>,
    /// Names of the largest items directly inside.
    pub children: Vec<String>,
}

/// There is no "safe" here, so no answer can become one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Review,
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Advice {
    pub what: String,
    /// Empty if the provider does not know.
    pub program: String,
    pub risk: Risk,
    pub consequence: String,
    pub confidence: Confidence,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
}

/// Never holds text from the server, which could repeat the key or the paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "code", content = "detail")]
pub enum Error {
    /// Not HTTPS, or not an address.
    BadUrl,
    NoKey,
    /// The user has not accepted sending paths to this server.
    NotAccepted,
    BadKey,
    NoCredit,
    ModelNotFound,
    RateLimit,
    Unreachable,
    Timeout,
    Refused,
    CutOff,
    BadAnswer,
    Http(u16),
    AiBusy,
    /// The model cannot call tools, so it cannot chat about a scan.
    NoTools,
    /// The server gives no list of models.
    NoModels,
}

impl Error {
    /// The next batch may still work.
    fn only_this_batch(self) -> bool {
        matches!(self, Error::Refused | Error::CutOff | Error::BadAnswer)
    }
}
