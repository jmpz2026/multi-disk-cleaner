//! Action log, one JSON object per line. Nothing is deleted unless its line is written first.

use mdc_rules::{env::Env, Verdict};
use serde::Serialize;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Log {
    file: File,
    run: u64,
    next: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case", tag = "action")]
pub enum What<'a> {
    Recycle { path: &'a str, rule: &'a str, verdict: &'a str, size: u64, files: u32 },
    Command { rule: &'a str, program: &'a str, args: &'a [&'a str] },
}

#[derive(Serialize)]
struct Line<'a, T: Serialize> {
    /// Milliseconds since 1970, UTC.
    time: u64,
    /// The same for every action of one confirmation.
    run: u64,
    id: u32,
    event: &'a str,
    #[serde(flatten)]
    data: T,
}

#[derive(Serialize)]
struct End<'a, T: Serialize> {
    outcome: &'a T,
}

pub fn verdict_name(v: Verdict) -> &'static str {
    match v {
        Verdict::Safe => "safe",
        Verdict::Review => "review",
        Verdict::Keep => "keep",
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Log {
    pub fn default_path(env: &Env) -> Option<PathBuf> {
        Some(Path::new(env.var("localappdata").first()?).join("MultiDiskCleaner").join("actions.jsonl"))
    }

    pub fn open(path: &Path) -> io::Result<Log> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Log { file: OpenOptions::new().create(true).append(true).open(path)?, run: now(), next: 0 })
    }

    fn write(&mut self, id: u32, event: &str, data: impl Serialize) -> io::Result<()> {
        let mut s = serde_json::to_string(&Line { time: now(), run: self.run, id, event, data })?;
        s.push('\n');
        self.file.write_all(s.as_bytes())?;
        self.file.sync_data()
    }

    pub fn start(&mut self, what: &What) -> io::Result<u32> {
        let id = self.next;
        self.next += 1;
        self.write(id, "start", what)?;
        Ok(id)
    }

    pub fn end(&mut self, id: u32, outcome: &impl Serialize) -> io::Result<()> {
        self.write(id, "end", End { outcome })
    }
}
