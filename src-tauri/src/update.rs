//! Looks for a newer version on GitHub and installs it when the user asks. Only a signed installer is run,
//! and never while there is other work in progress.

use crate::ai::{test_dir, work, Fail};
use crate::commands::App;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering::*};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Also covers the download, on a slow connection.
const PATIENCE: Duration = Duration::from_secs(600);
const SETTING: &str = "updates";

#[derive(Default)]
pub struct Updates {
    /// The one shown to the user, so that no other can be installed.
    found: Mutex<Option<Update>>,
    got: AtomicU64,
    total: AtomicU64,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "code")]
pub enum Error {
    #[serde(rename = "update-check")]
    Check,
    #[serde(rename = "update-signature")]
    Signature,
    #[serde(rename = "update-failed")]
    Failed,
}

#[derive(Serialize)]
pub struct Status {
    version: String,
    /// Look for a new version when the window opens.
    auto: bool,
}

/// Test builds can use their own server and key. A published build cannot.
fn test_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|_| cfg!(debug_assertions))
}

#[tauri::command]
pub async fn update_status(handle: AppHandle, app: State<'_, App>) -> Result<Status, Fail> {
    let (ai, version) = (app.ai(), handle.package_info().version.to_string());
    let auto = work(move || Ok(ai.db()?.setting(SETTING)?.as_deref() != Some("off"))).await?;
    Ok(Status { version, auto })
}

#[tauri::command]
pub async fn update_auto(app: State<'_, App>, on: bool) -> Result<(), Fail> {
    let ai = app.ai();
    work(move || Ok(ai.db()?.set(SETTING, if on { "on" } else { "off" })?)).await
}

/// The newer version, if there is one. The request says nothing about this computer or its files.
#[tauri::command]
pub async fn update_check(handle: AppHandle, updates: State<'_, Updates>) -> Result<Option<String>, Fail> {
    let url = test_env("MDC_UPDATE_URL");
    if url.is_none() && test_dir().is_some() {
        return Ok(None);
    }
    let look = async {
        let mut b = handle.updater_builder().timeout(PATIENCE);
        if let Some(u) = url {
            b = b.endpoints(vec![u.parse()?])?.pubkey(test_env("MDC_UPDATE_KEY").unwrap_or_default());
        }
        b.build()?.check().await
    };
    let found = look.await.map_err(|_: tauri_plugin_updater::Error| Fail::Update(Error::Check))?;
    let version = found.as_ref().map(|u| u.version.clone());
    *updates.found.lock().unwrap() = found;
    Ok(version)
}

/// Bytes downloaded, and how many there are. 0 if unknown.
#[tauri::command]
pub fn update_progress(updates: State<'_, Updates>) -> (u64, u64) {
    (updates.got.load(SeqCst), updates.total.load(SeqCst))
}

/// Closes the program when the installer starts, which opens the new version. It only returns if it fails.
#[tauri::command]
pub async fn update_install(app: State<'_, App>, updates: State<'_, Updates>, version: String) -> Result<(), Fail> {
    let update = updates.found.lock().unwrap().clone().filter(|u| u.version == version).ok_or(Fail::Update(Error::Failed))?;
    // Held until the end: no scan, cleanup, search or question can start meanwhile.
    let _work = app.hold()?;
    let ai = app.ai();
    let _ai = ai.hold()?;
    updates.got.store(0, SeqCst);
    updates.total.store(0, SeqCst);
    let chunk = |n: usize, total: Option<u64>| {
        updates.got.fetch_add(n as u64, SeqCst);
        updates.total.store(total.unwrap_or(0), SeqCst);
    };
    let bytes = update.download(chunk, || {}).await.map_err(why)?;
    update.install(bytes).map_err(why)
}

/// The text of the error could hold paths or text from the server.
fn why(e: tauri_plugin_updater::Error) -> Fail {
    use tauri_plugin_updater::Error as E;
    Fail::Update(match e {
        E::Io(_) | E::Reqwest(_) | E::Network(_) => Error::Failed,
        // Everything else left is about the signature, its text or its version.
        _ => Error::Signature,
    })
}
