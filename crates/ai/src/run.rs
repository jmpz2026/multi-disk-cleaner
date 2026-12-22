use crate::provider::Client;
use crate::{answer, prompt, Advice, Error, Folder, Lang, Target, Usage, BATCH};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use std::time::Duration;

pub trait Cache: Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn put(&self, key: &str, value: &str);
}

/// Shared with whoever is waiting.
#[derive(Default)]
pub struct Watch {
    pub done: AtomicUsize,
    pub cancel: AtomicBool,
}

impl Watch {
    pub(crate) async fn cancelled(&self) {
        while !self.cancel.load(SeqCst) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub advice: Vec<(u32, Advice)>,
    pub from_cache: usize,
    /// Folders that were sent and got no valid answer.
    pub unanswered: usize,
    pub usage: Usage,
    pub cancelled: bool,
    /// Why it stopped early, or why the last bad batch failed.
    pub error: Option<Error>,
}

/// Changes with the folder, the server, the model, the language or the prompt.
pub fn cache_key(t: &Target, lang: Lang, f: &Folder) -> String {
    // The number belongs to one scan only.
    let same = Folder { id: 0, ..f.clone() };
    let all = (prompt::VERSION, t.kind, t.server(), &t.model, lang, same);
    blake3::hash(&serde_json::to_vec(&all).expect("plain data")).to_hex().to_string()
}

/// Keeps what it got if it stops halfway. The caller has already asked the user for permission.
pub async fn analyze(t: &Target, key: Option<&str>, lang: Lang, folders: &[Folder], cache: &dyn Cache, watch: &Watch) -> Outcome {
    let mut out = Outcome::default();
    let mut left: Vec<Folder> = Vec::new();
    for f in folders {
        match cache.get(&cache_key(t, lang, f)).and_then(|v| serde_json::from_str(&v).ok()) {
            Some(a) => out.advice.push((f.id, a)),
            None => left.push(f.clone()),
        }
    }
    out.from_cache = out.advice.len();
    watch.done.store(out.from_cache, SeqCst);
    if left.is_empty() {
        return out;
    }
    let client = match Client::new(t, key) {
        Ok(c) => c,
        Err(e) => {
            out.error = Some(e);
            return out;
        }
    };
    let system = prompt::system(lang);
    for batch in left.chunks(BATCH) {
        let user = prompt::user(batch);
        let mut got = Err(Error::BadAnswer);
        for _ in 0..2 {
            let (usage, text) = tokio::select! {
                biased;
                _ = watch.cancelled() => {
                    out.cancelled = true;
                    return out;
                }
                r = client.ask(&system, &user) => r,
            };
            out.usage.input += usage.input;
            out.usage.output += usage.output;
            got = text.and_then(|t| answer::read(&t, batch));
            // Only a malformed answer is worth paying for again.
            if got != Err(Error::BadAnswer) {
                break;
            }
        }
        match got {
            Ok(list) => {
                out.unanswered += batch.len() - list.len();
                for (id, a) in list {
                    let f = batch.iter().find(|f| f.id == id).expect("checked against the batch");
                    cache.put(&cache_key(t, lang, f), &serde_json::to_string(&a).expect("plain data"));
                    out.advice.push((id, a));
                }
            }
            Err(e) => {
                out.unanswered += batch.len();
                out.error = Some(e);
                if !e.only_this_batch() {
                    return out;
                }
            }
        }
        watch.done.fetch_add(batch.len(), SeqCst);
    }
    out
}
