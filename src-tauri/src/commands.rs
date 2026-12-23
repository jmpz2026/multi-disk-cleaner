//! Everything the interface can call. It sends scan numbers, item numbers and rule names, never paths
//! to delete nor command lines.

use crate::ai::Ai;
use crate::shell;
use mdc_cleaner::{bin, Log};
use mdc_rules::{rule, winapp2, Env, Protected, RuleSet, Verdict};
use mdc_scanner::{helper, walk, Progress};
use mdc_session::changes::{Changes, KEPT, LEAST};
use mdc_session::duplicates::Duplicates;
use mdc_session::session::*;
use mdc_session::{Error, Session, Store};
use mdc_store::history::Past;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};

#[derive(Default)]
pub struct App(Arc<Inner>);

#[derive(Default)]
struct Inner {
    store: Store,
    /// A scan, a cleanup or a search for duplicates is running.
    busy: AtomicBool,
    cleaning: AtomicBool,
    scan: Mutex<Arc<Progress>>,
    dupes: Mutex<Arc<mdc_dupes::Progress>>,
    cancel_clean: AtomicBool,
    cleaned: AtomicUsize,
    ai: Arc<Ai>,
    saved: Mutex<Option<Saved>>,
}

/// How the current scan went into the history.
#[derive(Clone)]
struct Saved {
    scan: u32,
    drive: String,
    id: Result<i64, String>,
}

impl App {
    pub fn cleaning(&self) -> bool {
        self.0.cleaning.load(SeqCst)
    }

    /// Nothing else can start until the result is dropped.
    pub fn hold(&self) -> Result<impl Send + use<>, Error> {
        Turn::take(&self.0)
    }

    pub fn ai(&self) -> Arc<Ai> {
        self.0.ai.clone()
    }

    /// The same application, for work that goes on after the command got its arguments.
    pub fn share(&self) -> App {
        App(self.0.clone())
    }

    /// For the chat: what changed since an earlier scan, the last one if none is given.
    pub fn compare(&self, scan: u32, past: Option<i64>) -> Result<Value, String> {
        const ROWS: usize = 40;
        let text = |e: Error| match e {
            Error::Other(s) => s,
            e => format!("{e:?}"),
        };
        let session = self.session(scan).map_err(text)?;
        let (now, db) = (saved(&self.0, scan).map_err(text)?, self.0.ai.db().map_err(text)?);
        let scans: Vec<_> = db.scans(&now.drive)?.into_iter().filter(|p| Ok(p.id) != now.id).collect();
        let Some(with) = scans.iter().find(|p| past.is_none_or(|id| p.id == id)) else {
            return Err(if scans.is_empty() { "There is no earlier scan of this drive." } else { "There is no earlier scan with that id." }.into());
        };
        let folders = db.folders(&now.drive, with.id)?.ok_or("That scan was forgotten.")?;
        let c = session.changes(&folders, KEPT, LEAST);
        let today = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let about = |p: &Past| json!({"id": p.id, "days_ago": (today - p.at).max(0) / 86_400, "hours_ago": (today - p.at).max(0) / 3600, "mode": if p.fast { "fast" } else { "normal" }});
        Ok(json!({
            "compared_with": about(with),
            // A normal scan leaves out folders without permission, so the two may not see the same.
            "same_mode": with.fast == session.summary().fast,
            "bytes_before": c.before,
            "bytes_now": c.after,
            "changes": c.rows.iter().take(ROWS).collect::<Vec<_>>(),
            "changes_left_out": c.hidden + c.rows.len().saturating_sub(ROWS),
            "earlier_scans": scans.iter().map(about).collect::<Vec<_>>(),
        }))
    }

    pub fn session(&self, scan: u32) -> Result<Arc<Session>, Error> {
        self.0.store.get(scan)
    }
}

/// Only one of them at a time. Released even after a panic.
struct Turn(Arc<Inner>);

impl Turn {
    fn take(app: &Arc<Inner>) -> Result<Turn, Error> {
        match app.busy.swap(true, SeqCst) {
            true => Err(Error::Busy),
            false => Ok(Turn(app.clone())),
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.cleaning.store(false, SeqCst);
        self.0.busy.store(false, SeqCst);
    }
}

pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, Error> + Send + 'static) -> Result<T, Error> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| Error::Other(e.to_string()))?
}

fn other(e: impl std::fmt::Display) -> Error {
    Error::Other(e.to_string())
}

pub fn env() -> Result<Env, Error> {
    Env::system().ok_or_else(|| other("Windows did not report the known folders"))
}

#[derive(Serialize)]
pub struct Drive {
    letter: char,
    label: String,
    total: u64,
    free: u64,
    /// The fast scan only reads NTFS.
    ntfs: bool,
}

#[tauri::command]
pub async fn drives() -> Result<Vec<Drive>, Error> {
    blocking(|| {
        let drive = |v: shell::Volume| {
            let (total, free) = bin::space(&format!("{}:\\", v.letter))?;
            Some(Drive { letter: v.letter, label: v.label, total, free, ntfs: v.format == "NTFS" })
        };
        Ok(shell::volumes().into_iter().filter_map(drive).collect())
    })
    .await
}

/// Test builds can scan one folder instead of a whole drive.
fn target(letter: char) -> PathBuf {
    if cfg!(debug_assertions) {
        if let Some(p) = std::env::var_os("MDC_SCAN_ROOT") {
            return p.into();
        }
    }
    format!("{letter}:\\").into()
}

fn rules(list: Option<&Path>) -> Result<RuleSet, Error> {
    let env = env()?;
    let own = rule::builtin();
    // Without the imported list our own rules still work.
    let extra = match list.and_then(|p| std::fs::read_to_string(p).ok()) {
        Some(text) => winapp2::import(&text, &env, &Protected::new(&env), &winapp2::System, own.len()),
        None => Default::default(),
    };
    RuleSet::new(&env, own, extra).map_err(Error::Other)
}

#[tauri::command]
pub async fn scan(handle: AppHandle, app: State<'_, App>, letter: char, fast: bool) -> Result<Summary, Error> {
    let app = app.0.clone();
    let list = handle.path().resource_dir().ok().map(|d| d.join("rules/winapp2/Winapp2.ini"));
    blocking(move || {
        let _turn = Turn::take(&app)?;
        let letter = letter.to_ascii_uppercase();
        let volume = shell::volumes().into_iter().find(|v| v.letter == letter).ok_or(Error::NotFound)?;
        // Its answers would be about the old scan.
        app.ai.cancel();
        let progress = Arc::new(Progress::default());
        *app.scan.lock().unwrap() = progress.clone();
        let found = if fast { helper::scan_elevated(letter, &progress) } else { walk::scan(&target(letter), &progress) };
        let found = found.map_err(|e| match e {
            mdc_scanner::Error::Declined => Error::Declined,
            mdc_scanner::Error::Cancelled => Error::Cancelled,
            e => other(e),
        })?;
        let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_err(other)?.as_secs();
        let session = Session::new(rules(list.as_deref())?, found, fast, (unix + 11_644_473_600) * 10_000_000);
        if progress.cancel.load(SeqCst) {
            return Err(Error::Cancelled);
        }
        let session = app.store.put(session);
        let sum = session.summary();
        let drive = format!("{:08X} {}", volume.serial, sum.root);
        let past = Past { id: 0, at: unix as i64, fast, size: sum.size, free: sum.free };
        // Without a history the scan is still good. The changes view tells the user.
        let id = app.ai.db().and_then(|db| {
            db.save_scan(&drive, &past, &session.large_folders(KEPT)).map_err(Error::Other)
        });
        let id = id.map_err(|e| match e {
            Error::Other(s) => s,
            e => format!("{e:?}"),
        });
        *app.saved.lock().unwrap() = Some(Saved { scan: sum.scan, drive, id });
        Ok(sum)
    })
    .await
}

#[derive(Serialize)]
pub struct ScanProgress {
    files: u64,
    bytes: u64,
}

#[tauri::command]
pub fn scan_progress(app: State<'_, App>) -> ScanProgress {
    let p = app.0.scan.lock().unwrap();
    ScanProgress { files: p.files.load(Relaxed), bytes: p.bytes.load(Relaxed) }
}

#[tauri::command]
pub fn cancel_scan(app: State<'_, App>) {
    app.0.scan.lock().unwrap().cancel.store(true, SeqCst);
}

/// Runs a question about scan number `scan` outside the window thread.
async fn ask<T: Send + 'static>(
    app: State<'_, App>,
    scan: u32,
    f: impl FnOnce(&Session) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    let session = app.0.store.get(scan)?;
    blocking(move || f(&session)).await
}

#[tauri::command]
pub async fn summary(app: State<'_, App>, scan: u32) -> Result<Summary, Error> {
    ask(app, scan, |s| Ok(s.summary())).await
}

#[tauri::command]
pub async fn children(app: State<'_, App>, scan: u32, id: u32, offset: usize, limit: usize) -> Result<Page<Row>, Error> {
    ask(app, scan, move |s| s.children(id, offset, limit)).await
}

#[tauri::command]
pub async fn detail(app: State<'_, App>, scan: u32, id: u32) -> Result<Detail, Error> {
    ask(app, scan, move |s| s.detail(id)).await
}

#[tauri::command]
pub async fn treemap(app: State<'_, App>, scan: u32, id: u32, width: f64, height: f64) -> Result<Vec<Cell>, Error> {
    ask(app, scan, move |s| s.treemap(id, width, height)).await
}

#[tauri::command]
pub async fn groups(app: State<'_, App>, scan: u32) -> Result<Vec<Group>, Error> {
    ask(app, scan, |s| Ok(s.groups())).await
}

#[tauri::command]
pub async fn items(
    app: State<'_, App>,
    scan: u32,
    rule: String,
    verdict: Verdict,
    offset: usize,
    limit: usize,
) -> Result<Page<Item>, Error> {
    ask(app, scan, move |s| Ok(s.items(&rule, verdict, offset, limit))).await
}

#[tauri::command]
pub async fn safe_ids(app: State<'_, App>, scan: u32, rule: String) -> Result<Vec<(u32, u64)>, Error> {
    ask(app, scan, move |s| Ok(s.safe_ids(&rule))).await
}

#[tauri::command]
pub async fn prepare(app: State<'_, App>, scan: u32, marks: Vec<Mark>, commands: Vec<String>) -> Result<PlanView, Error> {
    ask(app, scan, move |s| s.prepare(&marks, &commands)).await
}

#[tauri::command]
pub async fn clean(app: State<'_, App>, scan: u32, token: u64) -> Result<Cleaned, Error> {
    let app = app.0.clone();
    blocking(move || {
        let _turn = Turn::take(&app)?;
        let session = app.store.get(scan)?;
        let log = Log::default_path(&env()?).ok_or_else(|| other("no place for the action log"))?;
        app.cancel_clean.store(false, SeqCst);
        app.cleaned.store(0, SeqCst);
        app.cleaning.store(true, SeqCst);
        session.clean(token, &log, &app.cancel_clean, &mut |_| {
            app.cleaned.fetch_add(1, SeqCst);
        })
    })
    .await
}

/// How many actions of the current cleanup have ended.
#[tauri::command]
pub fn clean_progress(app: State<'_, App>) -> usize {
    app.0.cleaned.load(SeqCst)
}

#[tauri::command]
pub fn cancel_clean(app: State<'_, App>) {
    app.0.cancel_clean.store(true, SeqCst);
}

#[tauri::command]
pub async fn open_bin() -> Result<bool, Error> {
    blocking(|| Ok(shell::open_bin())).await
}

#[tauri::command]
pub async fn reveal(app: State<'_, App>, scan: u32, id: u32) -> Result<bool, Error> {
    ask(app, scan, move |s| Ok(shell::reveal(&s.path(id)?))).await
}

#[derive(Serialize)]
pub struct PastScan {
    id: i64,
    at: i64,
    fast: bool,
}

#[derive(Serialize)]
pub struct History {
    /// Earlier scans of the same drive, newest first.
    past: Vec<PastScan>,
    /// Why the current scan could not be saved.
    error: Option<String>,
}

fn saved(app: &Inner, scan: u32) -> Result<Saved, Error> {
    app.store.get(scan)?;
    app.saved.lock().unwrap().clone().filter(|s| s.scan == scan).ok_or(Error::StaleScan)
}

#[tauri::command]
pub async fn history(app: State<'_, App>, scan: u32) -> Result<History, Error> {
    let app = app.0.clone();
    blocking(move || {
        let now = saved(&app, scan)?;
        let past = app.ai.db()?.scans(&now.drive).map_err(Error::Other)?.into_iter();
        let past = past.filter(|p| Ok(p.id) != now.id).map(|p| PastScan { id: p.id, at: p.at, fast: p.fast });
        Ok(History { past: past.collect(), error: now.id.err() })
    })
    .await
}

#[tauri::command]
pub async fn changes(app: State<'_, App>, scan: u32, past: i64) -> Result<Changes, Error> {
    let app = app.0.clone();
    blocking(move || {
        let session = app.store.get(scan)?;
        let folders = app.ai.db()?.folders(&saved(&app, scan)?.drive, past).map_err(Error::Other)?;
        Ok(session.changes(&folders.ok_or(Error::NotFound)?, KEPT, LEAST))
    })
    .await
}

/// Reads the files that could be copies. A scan or a cleanup has to wait until it ends or is cancelled.
#[tauri::command]
pub async fn find_duplicates(app: State<'_, App>, scan: u32) -> Result<(), Error> {
    let app = app.0.clone();
    blocking(move || {
        let _turn = Turn::take(&app)?;
        let session = app.store.get(scan)?;
        let progress = Arc::new(mdc_dupes::Progress::default());
        *app.dupes.lock().unwrap() = progress.clone();
        session.find_duplicates(mdc_dupes::LEAST, &progress)
    })
    .await
}

/// Bytes read and bytes to read. The second is 0 while candidates are still being chosen.
#[tauri::command]
pub fn duplicates_progress(app: State<'_, App>) -> (u64, u64) {
    let p = app.0.dupes.lock().unwrap();
    (p.done.load(Relaxed), p.total.load(Relaxed))
}

#[tauri::command]
pub fn cancel_duplicates(app: State<'_, App>) {
    app.0.dupes.lock().unwrap().cancel.store(true, SeqCst);
}

/// `None` if there was no search in this scan.
#[tauri::command]
pub async fn duplicates(app: State<'_, App>, scan: u32, offset: usize, limit: usize) -> Result<Option<Duplicates>, Error> {
    ask(app, scan, move |s| Ok(s.duplicates(offset, limit))).await
}

/// Forgets the past scans of every drive.
#[tauri::command]
pub async fn clear_history(app: State<'_, App>) -> Result<(), Error> {
    let app = app.0.clone();
    blocking(move || app.ai.db()?.clear_scans().map_err(Error::Other)).await
}
