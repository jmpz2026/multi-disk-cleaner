//! AI settings and analysis. Requests leave from here, so the window keeps no network access.
//! A saved key never goes back to the interface.

use crate::commands::{blocking, env, App};
use mdc_ai::{analyze, cache_key, estimate, price, Cache, Conversation, Estimate, Folder, Kind, Lang, Target, Tools, Usage, Watch, COMPARE};
use mdc_cleaner::Log;
use mdc_session::chat::{arguments, Proposed};
use mdc_session::session::Advised;
use mdc_session::unknown::LEAST;
use mdc_session::{Error, Session};
use mdc_store::{Db, Keys};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{Arc, Mutex};
use tauri::State;

#[derive(Serialize)]
#[serde(untagged)]
pub enum Fail {
    Ai(mdc_ai::Error),
    Update(crate::update::Error),
    Other(Error),
}

impl From<mdc_ai::Error> for Fail {
    fn from(e: mdc_ai::Error) -> Fail {
        Fail::Ai(e)
    }
}

impl From<Error> for Fail {
    fn from(e: Error) -> Fail {
        Fail::Other(e)
    }
}

impl From<String> for Fail {
    fn from(e: String) -> Fail {
        Fail::Other(Error::Other(e))
    }
}

#[derive(Default)]
pub struct Ai {
    db: Mutex<Option<Arc<Db>>>,
    busy: AtomicBool,
    watch: Mutex<Arc<Watch>>,
    /// Only in memory. Out of here while it waits for an answer.
    talk: Mutex<Option<Talk>>,
}

impl Ai {
    /// Also keeps the past scans.
    pub fn db(&self) -> Result<Arc<Db>, Error> {
        let mut slot = self.db.lock().unwrap();
        if let Some(d) = &*slot {
            return Ok(d.clone());
        }
        let dir = match test_dir() {
            Some(d) => d,
            None => {
                let log = Log::default_path(&env()?).ok_or_else(|| Error::Other("no place for the settings".into()))?;
                log.parent().map(PathBuf::from).unwrap_or_default()
            }
        };
        let db = Arc::new(Db::open(&dir.join("data.sqlite")).map_err(Error::Other)?);
        *slot = Some(db.clone());
        Ok(db)
    }

    /// No request can start until the result is dropped.
    pub fn hold(self: &Arc<Self>) -> Result<impl Send + use<>, Fail> {
        Ok(Turn::take(self)?.0)
    }

    pub fn cancel(&self) {
        self.watch.lock().unwrap().cancel.store(true, SeqCst);
    }
}

struct Turn(Arc<Ai>);

impl Turn {
    /// One request at a time, with a way to cancel it.
    fn take(ai: &Arc<Ai>) -> Result<(Turn, Arc<Watch>), Fail> {
        if ai.busy.swap(true, SeqCst) {
            return Err(mdc_ai::Error::AiBusy.into());
        }
        let turn = Turn(ai.clone());
        let watch = Arc::new(Watch::default());
        *ai.watch.lock().unwrap() = watch.clone();
        Ok((turn, watch))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.busy.store(false, SeqCst);
    }
}

/// Test builds can keep settings and keys apart from the real ones.
pub fn test_dir() -> Option<PathBuf> {
    std::env::var_os("MDC_DATA_DIR").filter(|_| cfg!(debug_assertions)).map(PathBuf::from)
}

fn keys() -> Keys {
    Keys { service: if test_dir().is_some() { "MultiDiskCleaner-test" } else { "MultiDiskCleaner" } }
}

struct Preset {
    id: &'static str,
    kind: Kind,
    base_url: &'static str,
    /// The first one is the default.
    models: &'static [&'static str],
}

const fn open(id: &'static str, base_url: &'static str, models: &'static [&'static str]) -> Preset {
    Preset { id, kind: Kind::OpenAi, base_url, models }
}

const PRESETS: &[Preset] = &[
    Preset {
        id: "claude",
        kind: Kind::Claude,
        base_url: "https://api.anthropic.com",
        models: &["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"],
    },
    open("deepseek", "https://api.deepseek.com", &["deepseek-flash", "deepseek-v4-pro"]),
    open("openai", "https://api.openai.com/v1", &[]),
    open("openrouter", "https://openrouter.ai/api/v1", &[]),
    open("ollama", "http://localhost:11434/v1", &[]),
    open("lmstudio", "http://localhost:1234/v1", &[]),
    open("custom", "", &[]),
];

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    current: Option<String>,
    /// Base URL and model by provider.
    targets: HashMap<String, (String, String)>,
    /// Servers the user agreed to send paths to.
    accepted: HashSet<String>,
    /// Servers the user agreed to chat with, which can get any path of the drive.
    #[serde(default)]
    chat: HashSet<String>,
}

impl Saved {
    fn load(db: &Db) -> Result<Saved, String> {
        // Unreadable settings count as none, so the notice shows again.
        Ok(db.setting("ai")?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
    }

    fn target(&self, p: &Preset) -> Target {
        let (url, model) = self.targets.get(p.id).cloned().unwrap_or_else(|| (p.base_url.into(), p.models.first().copied().unwrap_or_default().into()));
        Target { kind: p.kind, base_url: if p.kind == Kind::Claude { p.base_url.into() } else { url }, model }
    }

    fn current(&self) -> Option<Target> {
        PRESETS.iter().find(|p| Some(p.id) == self.current.as_deref()).map(|p| self.target(p))
    }
}

#[derive(Serialize)]
pub struct Provider {
    id: &'static str,
    base_url: String,
    fixed_url: bool,
    model: String,
    models: &'static [&'static str],
    /// `None` if the address is not valid.
    server: Option<String>,
    has_key: bool,
    accepted: bool,
}

#[derive(Serialize)]
pub struct Settings {
    current: Option<String>,
    providers: Vec<Provider>,
}

fn view(db: &Db) -> Result<Settings, Fail> {
    let saved = Saved::load(db)?;
    let mut providers = Vec::new();
    for p in PRESETS {
        let t = saved.target(p);
        let server = t.server();
        let has_key = match &server {
            Some(s) => keys().get(s)?.is_some(),
            None => false,
        };
        providers.push(Provider {
            id: p.id,
            fixed_url: p.kind == Kind::Claude,
            models: p.models,
            has_key,
            accepted: server.as_ref().is_some_and(|s| saved.accepted.contains(s)),
            server,
            base_url: t.base_url,
            model: t.model,
        });
    }
    Ok(Settings { current: saved.current, providers })
}

pub async fn work<T: Send + 'static>(f: impl FnOnce() -> Result<T, Fail> + Send + 'static) -> Result<T, Fail> {
    blocking(move || Ok(f())).await?
}

#[tauri::command]
pub async fn ai_settings(app: State<'_, App>) -> Result<Settings, Fail> {
    let ai = app.ai();
    work(move || view(&*ai.db()?)).await
}

/// The models to choose from. Sends the key, but no paths, so it does not need the notice accepted.
/// Without a key it uses the one saved for that same server.
#[tauri::command]
pub async fn ai_models(provider: String, base_url: String, key: Option<String>) -> Result<Vec<String>, Fail> {
    let p = PRESETS.iter().find(|p| p.id == provider).ok_or(Error::NotFound)?;
    let base_url = if p.kind == Kind::Claude { p.base_url.into() } else { base_url };
    let t = Target { kind: p.kind, base_url, model: String::new() };
    let server = t.server().ok_or(mdc_ai::Error::BadUrl)?;
    let key = match key.filter(|k| !k.trim().is_empty()) {
        Some(k) => Some(k),
        None => work(move || Ok(keys().get(&server)?)).await?,
    };
    let ids = mdc_ai::models(&t, key.as_deref()).await?;
    Ok(if p.kind == Kind::Claude { short_names(p.models, ids) } else { ids })
}

/// Claude can list a model only by its dated name. The short names also work, and their price is known.
fn short_names(known: &[&str], ids: Vec<String>) -> Vec<String> {
    let dated = |id: &str| known.iter().any(|k| id.strip_prefix(k).is_some_and(|r| r.is_empty() || r.starts_with("-20")));
    known.iter().map(|k| k.to_string()).chain(ids.into_iter().filter(|id| !dated(id))).collect()
}

#[derive(Deserialize)]
pub struct Change {
    provider: String,
    base_url: String,
    model: String,
    /// `None` keeps the saved one and an empty text deletes it.
    key: Option<String>,
    /// The server named in the notice the user accepted.
    accept: Option<String>,
}

#[tauri::command]
pub async fn ai_save(app: State<'_, App>, change: Change) -> Result<Settings, Fail> {
    let ai = app.ai();
    work(move || {
        let db = ai.db()?;
        let mut saved = Saved::load(&db)?;
        let p = PRESETS.iter().find(|p| p.id == change.provider).ok_or(Error::NotFound)?;
        saved.targets.insert(p.id.into(), (change.base_url.trim().into(), change.model.trim().into()));
        saved.current = Some(p.id.into());
        let t = saved.target(p);
        let server = t.server().ok_or(mdc_ai::Error::BadUrl)?;
        if t.model.is_empty() {
            return Err(mdc_ai::Error::ModelNotFound.into());
        }
        if let Some(a) = change.accept {
            // The user agreed to one server. It must be this one.
            if a != server {
                return Err(mdc_ai::Error::NotAccepted.into());
            }
            saved.accepted.insert(a);
        }
        match change.key.as_deref().map(str::trim) {
            None => {}
            Some("") => keys().delete(&server)?,
            Some(k) => keys().set(&server, k)?,
        }
        db.set("ai", &serde_json::to_string(&saved).map_err(|e| e.to_string())?)?;
        view(&db)
    })
    .await
}

/// The provider to use, only if it may be used.
fn ready(db: &Db) -> Result<(Target, Option<String>), Fail> {
    let saved = Saved::load(db)?;
    let t = saved.current().ok_or(mdc_ai::Error::BadUrl)?;
    let server = t.server().ok_or(mdc_ai::Error::BadUrl)?;
    if !t.local() && !saved.accepted.contains(&server) {
        return Err(mdc_ai::Error::NotAccepted.into());
    }
    let key = keys().get(&server)?;
    if key.is_none() && (!t.local() || t.kind == Kind::Claude) {
        return Err(mdc_ai::Error::NoKey.into());
    }
    Ok((t, key))
}

struct Cached(Arc<Db>);

impl Cache for Cached {
    fn get(&self, key: &str) -> Option<String> {
        self.0.cached(key).ok().flatten()
    }

    fn put(&self, key: &str, value: &str) {
        // Without the cache the answer still reaches the user.
        let _ = self.0.cache(key, value);
    }
}

/// Test scans are small.
fn unknown(s: &Session) -> Vec<Folder> {
    s.unknown(if test_dir().is_some() { 1 << 20 } else { LEAST })
}

#[derive(Serialize)]
pub struct Offer {
    server: String,
    model: String,
    local: bool,
    folders: usize,
    size: u64,
    cached: usize,
    estimate: Estimate,
}

#[tauri::command]
pub async fn ai_estimate(app: State<'_, App>, scan: u32, lang: Lang) -> Result<Offer, Fail> {
    let (ai, session) = (app.ai(), app.session(scan)?);
    work(move || {
        let db = ai.db()?;
        let (t, _) = ready(&db)?;
        let all = unknown(&session);
        let cache = Cached(db);
        let new: Vec<Folder> = all.iter().filter(|f| cache.get(&cache_key(&t, lang, f)).is_none()).cloned().collect();
        Ok(Offer {
            server: t.server().unwrap_or_default(),
            local: t.local(),
            folders: all.len(),
            size: all.iter().map(|f| f.bytes).sum(),
            cached: all.len() - new.len(),
            estimate: estimate(&t, lang, &new),
            model: t.model,
        })
    })
    .await
}

#[derive(Serialize)]
pub struct Analysis {
    explained: usize,
    from_cache: usize,
    unanswered: usize,
    usage: Usage,
    cost: Option<f64>,
    cancelled: bool,
    error: Option<mdc_ai::Error>,
}

/// `server` and `model` are the ones shown with the estimate.
#[tauri::command]
pub async fn ai_analyze(app: State<'_, App>, scan: u32, lang: Lang, server: String, model: String) -> Result<Analysis, Fail> {
    let (ai, session) = (app.ai(), app.session(scan)?);
    let (_turn, watch) = Turn::take(&ai)?;
    let s = session.clone();
    let (db, t, key, folders) = work(move || {
        let db = ai.db()?;
        let (t, key) = ready(&db)?;
        if t.server().as_deref() != Some(&server) || t.model != model {
            return Err(mdc_ai::Error::NotAccepted.into());
        }
        Ok((db, t, key, unknown(&s)))
    })
    .await?;
    let o = analyze(&t, key.as_deref(), lang, &folders, &Cached(db), &watch).await;
    let explained = o.advice.len();
    session.advise(o.advice);
    Ok(Analysis {
        explained,
        from_cache: o.from_cache,
        unanswered: o.unanswered,
        usage: o.usage,
        cost: price(&t).map(|p| p.cost(o.usage)),
        cancelled: o.cancelled,
        error: o.error,
    })
}

/// Folders already answered.
#[tauri::command]
pub fn ai_progress(app: State<'_, App>) -> usize {
    app.ai().watch.lock().unwrap().done.load(SeqCst)
}

#[tauri::command]
pub fn ai_cancel(app: State<'_, App>) {
    app.ai().cancel();
}

#[tauri::command]
pub async fn ai_advice(app: State<'_, App>, scan: u32) -> Result<Vec<Advised>, Fail> {
    let session = app.session(scan)?;
    work(move || Ok(session.advised())).await
}

/// A conversation about one scan with one model.
struct Talk {
    scan: u32,
    /// Another key also means another conversation.
    key: Option<String>,
    with: Conversation,
    usage: Usage,
    cost: Option<f64>,
}

#[derive(Serialize)]
pub struct ChatStatus {
    server: String,
    model: String,
    local: bool,
    /// The chat has its own notice, because it can send more than the analysis.
    accepted: bool,
}

fn chat_view(db: &Db) -> Result<ChatStatus, Fail> {
    let (t, _) = ready(db)?;
    let server = t.server().unwrap_or_default();
    let accepted = t.local() || Saved::load(db)?.chat.contains(&server);
    Ok(ChatStatus { local: t.local(), accepted, server, model: t.model })
}

#[tauri::command]
pub async fn chat_status(app: State<'_, App>) -> Result<ChatStatus, Fail> {
    let ai = app.ai();
    work(move || chat_view(&*ai.db()?)).await
}

/// `server` is the one named in the notice.
#[tauri::command]
pub async fn chat_accept(app: State<'_, App>, server: String) -> Result<ChatStatus, Fail> {
    let ai = app.ai();
    work(move || {
        let db = ai.db()?;
        if ready(&db)?.0.server().as_deref() != Some(&server) {
            return Err(mdc_ai::Error::NotAccepted.into());
        }
        let mut saved = Saved::load(&db)?;
        saved.chat.insert(server);
        db.set("ai", &serde_json::to_string(&saved).map_err(|e| e.to_string())?)?;
        chat_view(&db)
    })
    .await
}

/// What the model can look at while it answers one question.
struct Look {
    app: App,
    session: Arc<Session>,
    lang: Lang,
    proposed: Mutex<Vec<Proposed>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Compare {
    past: Option<i64>,
}

impl Tools for Look {
    fn call(&self, name: &str, input: &Value) -> Result<Value, String> {
        if name == COMPARE {
            return self.app.compare(self.session.scan(), arguments::<Compare>(input)?.past);
        }
        self.session.look(name, input, self.lang, &mut self.proposed.lock().unwrap())
    }
}

#[derive(Serialize)]
pub struct ChatAnswer {
    text: String,
    looked: usize,
    proposed: Vec<Proposed>,
    /// Of the whole conversation, with the questions that failed.
    usage: Usage,
    cost: Option<f64>,
    cancelled: bool,
    error: Option<mdc_ai::Error>,
}

/// `server` and `model` are the ones the user sees. `fresh` starts another conversation.
#[tauri::command]
pub async fn chat_ask(
    app: State<'_, App>, scan: u32, lang: Lang, server: String, model: String, question: String, fresh: bool,
) -> Result<ChatAnswer, Fail> {
    let (ai, session) = (app.ai(), app.session(scan)?);
    let (_turn, watch) = Turn::take(&ai)?;
    let old = ai.talk.lock().unwrap().take();
    let from = ai.clone();
    let mut talk = work(move || {
        let db = from.db()?;
        let (t, key) = ready(&db)?;
        if t.server().as_deref() != Some(&server) || t.model != model || !chat_view(&db)?.accepted {
            return Err(mdc_ai::Error::NotAccepted.into());
        }
        match old.filter(|o| !fresh && o.scan == scan && o.key == key && *o.with.target() == t) {
            Some(o) => Ok(o),
            None => Ok(Talk { scan, with: Conversation::new(&t, key.as_deref())?, key, usage: Usage::default(), cost: Some(0.0) }),
        }
    })
    .await?;
    let look = Look { app: app.share(), session, lang, proposed: Mutex::default() };
    let said = talk.with.ask(&question, &look, &watch).await;
    talk.usage.input += said.usage.input;
    talk.usage.output += said.usage.output;
    talk.cost = talk.cost.zip(said.cost).map(|(a, b)| a + b);
    let (usage, cost) = (talk.usage, talk.cost);
    *ai.talk.lock().unwrap() = Some(talk);
    // Without its answer a proposal has no explanation.
    let proposed = if said.text.is_empty() { Vec::new() } else { look.proposed.into_inner().unwrap() };
    Ok(ChatAnswer { text: said.text, looked: said.looked, proposed, usage, cost, cancelled: said.cancelled, error: said.error })
}

#[cfg(test)]
mod tests {
    use super::short_names;

    #[test]
    fn a_dated_name_does_not_repeat_a_known_model() {
        let ids = ["claude-new-6", "claude-haiku-5-5-20261001", "claude-opus-5-6"].map(String::from).to_vec();
        assert_eq!(short_names(&["claude-opus-5-6", "claude-haiku-5-5"], ids), ["claude-opus-5-6", "claude-haiku-5-5", "claude-new-6"]);
    }
}
