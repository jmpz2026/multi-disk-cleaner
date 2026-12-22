//! What the interface can ask about one finished scan. It has no window code, so it can be tested alone.

pub mod changes;
pub mod chat;
pub mod duplicates;
pub mod kinds;
pub mod session;
pub mod treemap;
pub mod unknown;

use serde::Serialize;
use std::sync::{Arc, Mutex};

pub use session::Session;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "code", content = "detail")]
pub enum Error {
    /// The request belongs to an earlier scan.
    StaleScan,
    /// The cleanup plan was already used or replaced.
    StalePlan,
    NotFound,
    Busy,
    Declined,
    Cancelled,
    Other(String),
}

/// Holds the current scan. A new one replaces it and makes old numbers and plans useless.
#[derive(Default)]
pub struct Store {
    current: Mutex<(u32, Option<Arc<Session>>)>,
}

impl Store {
    pub fn put(&self, session: Session) -> Arc<Session> {
        let mut c = self.current.lock().unwrap();
        c.0 += 1;
        let s = Arc::new(session.numbered(c.0));
        c.1 = Some(s.clone());
        s
    }

    pub fn get(&self, scan: u32) -> Result<Arc<Session>, Error> {
        let c = self.current.lock().unwrap();
        c.1.clone().filter(|s| s.scan() == scan).ok_or(Error::StaleScan)
    }
}
