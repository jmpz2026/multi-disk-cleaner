//! Settings, the cache of AI answers and past scans in SQLite, and API keys in the Windows Credential Manager.

pub mod history;

use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Mutex;

pub struct Db(Mutex<Connection>);

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Db {
    pub fn open(path: &Path) -> Result<Db, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(text)?;
        }
        let c = Connection::open(path).map_err(text)?;
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS ai_cache(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;",
        )
        .map_err(text)?;
        c.execute_batch(history::TABLES).map_err(text)?;
        Ok(Db(Mutex::new(c)))
    }

    fn read(&self, sql: &str, key: &str) -> Result<Option<String>, String> {
        self.0.lock().unwrap().query_row(sql, [key], |r| r.get(0)).optional().map_err(text)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>, String> {
        self.read("SELECT value FROM settings WHERE key = ?1", key)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<(), String> {
        let sql = "INSERT INTO settings VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value";
        self.0.lock().unwrap().execute(sql, params![key, value]).map(drop).map_err(text)
    }

    pub fn cached(&self, key: &str) -> Result<Option<String>, String> {
        self.read("SELECT value FROM ai_cache WHERE key = ?1", key)
    }

    pub fn cache(&self, key: &str, value: &str) -> Result<(), String> {
        let sql = "INSERT INTO ai_cache VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value";
        self.0.lock().unwrap().execute(sql, params![key, value]).map(drop).map_err(text)
    }
}

/// Keys belong to a server, not to a provider name. Pointing a provider at another address never sends it an old key.
pub struct Keys {
    pub service: &'static str,
}

impl Keys {
    fn entry(&self, server: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(self.service, server).map_err(text)
    }

    pub fn get(&self, server: &str) -> Result<Option<String>, String> {
        match self.entry(server)?.get_password() {
            Ok(k) => Ok(Some(k)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(text(e)),
        }
    }

    pub fn set(&self, server: &str, key: &str) -> Result<(), String> {
        self.entry(server)?.set_password(key).map_err(text)
    }

    pub fn delete(&self, server: &str) -> Result<(), String> {
        match self.entry(server)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(text(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_survive_reopening() {
        let dir = std::env::temp_dir().join(format!("mdc-store-{}", std::process::id()));
        let file = dir.join("sub").join("data.sqlite");
        let db = Db::open(&file).unwrap();
        assert_eq!(db.setting("a").unwrap(), None);
        db.set("a", "1").unwrap();
        db.set("a", "2").unwrap();
        db.cache("a", "other table").unwrap();
        drop(db);
        let db = Db::open(&file).unwrap();
        assert_eq!(db.setting("a").unwrap().as_deref(), Some("2"));
        assert_eq!(db.cached("a").unwrap().as_deref(), Some("other table"));
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keys_are_kept_by_server() {
        let keys = Keys { service: "MultiDiskCleaner-test" };
        let server = format!("https://test-{}.invalid", std::process::id());
        assert_eq!(keys.get(&server).unwrap(), None);
        keys.set(&server, "not-a-real-key").unwrap();
        assert_eq!(keys.get(&server).unwrap().as_deref(), Some("not-a-real-key"));
        assert_eq!(keys.get("https://another.invalid").unwrap(), None);
        keys.delete(&server).unwrap();
        keys.delete(&server).unwrap();
        assert_eq!(keys.get(&server).unwrap(), None);
    }
}
