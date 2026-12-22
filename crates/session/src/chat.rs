//! What the model of the chat can look at in one scan. It only reads, and every argument is checked here.

use crate::session::{Removed, Session};
use mdc_ai::{Lang, Risk, DETAIL, LARGEST, PROPOSE, SEARCH};
use mdc_cleaner::check;
use mdc_cleaner::plan::AI_RULE;
use mdc_rules::rule::Text;
use mdc_rules::Verdict;
use mdc_scanner::tree::flags;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Reverse;

const ROWS: usize = 20;
const MOST: usize = 50;

/// An item the user may mark. Marking it goes through the same checks as in any other view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Proposed {
    pub id: u32,
    pub path: String,
    pub size: u64,
    pub verdict: Verdict,
    /// Id of the rule, or the name for what an AI explained.
    pub rule: String,
    pub synced: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    text: String,
    limit: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Files,
    Folders,
    Cleanable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Largest {
    kind: Kind,
    folder: Option<u32>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Detail {
    id: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Propose {
    ids: Vec<u32>,
}

/// The arguments come from the model, so they can be anything.
pub fn arguments<T: DeserializeOwned>(input: &Value) -> Result<T, String> {
    T::deserialize(input).map_err(|e| format!("Wrong arguments: {e}"))
}

const NO_ID: &str = "There is no item with that id. Use an id from another result.";

impl Session {
    /// Answers one call. What it accepts to propose is added to `proposed`.
    pub fn look(&self, name: &str, input: &Value, lang: Lang, proposed: &mut Vec<Proposed>) -> Result<Value, String> {
        match name {
            SEARCH => self.search(arguments(input)?),
            LARGEST => self.largest(arguments(input)?),
            DETAIL => self.about(arguments::<Detail>(input)?.id, lang),
            PROPOSE => self.propose(&arguments::<Propose>(input)?.ids, proposed),
            _ => Err("There is no such tool.".into()),
        }
    }

    /// Every item that is still there, from one folder down and without it.
    fn below(&self, r: &Removed, from: u32, mut each: impl FnMut(u32)) {
        let mut todo = vec![from];
        while let Some(i) = todo.pop() {
            for &k in self.tree.children(i) {
                if !r.nodes.contains(&k) {
                    each(k);
                    todo.push(k);
                }
            }
        }
    }

    fn listed(&self, r: &Removed, mut found: Vec<u32>, limit: Option<usize>) -> Value {
        found.sort_by_key(|&k| (Reverse(self.size(r, k)), k));
        let limit = limit.unwrap_or(ROWS).clamp(1, MOST);
        let items: Vec<Value> = found.iter().take(limit).map(|&k| self.brief(r, k, true)).collect();
        json!({"total": found.len(), "items": items})
    }

    fn brief(&self, r: &Removed, id: u32, path: bool) -> Value {
        let name = if path { self.tree.path(id) } else { self.tree.name(id).to_string() };
        json!({
            "id": id,
            if path { "path" } else { "name" }: name,
            "bytes": self.size(r, id),
            "folder": self.tree.is_dir(id),
            "verdict": self.verdict(id),
        })
    }

    /// By a rule, or by an earlier analysis of that same folder.
    fn verdict(&self, id: u32) -> Option<Verdict> {
        let by_ai = || {
            Some(match self.advice.read().unwrap().get(&id)?.risk {
                Risk::Review => Verdict::Review,
                Risk::Keep => Verdict::Keep,
            })
        };
        self.hit_of(id).map(|h| h.verdict).or_else(by_ai)
    }

    fn search(&self, q: Search) -> Result<Value, String> {
        let text = q.text.trim().to_lowercase();
        if text.chars().count() < 2 {
            return Err("The text needs at least 2 characters.".into());
        }
        let r = self.removed.read().unwrap();
        let mut found = Vec::new();
        self.below(&r, 0, |k| {
            if self.tree.name(k).to_lowercase().contains(&text) {
                found.push(k);
            }
        });
        Ok(self.listed(&r, found, q.limit))
    }

    fn largest(&self, q: Largest) -> Result<Value, String> {
        let from = self.known(q.folder.unwrap_or(0)).map_err(|_| NO_ID)?;
        let r = self.removed.read().unwrap();
        let mut found = Vec::new();
        self.below(&r, from, |k| {
            let wanted = match q.kind {
                Kind::Files => !self.tree.is_dir(k),
                Kind::Folders => {
                    let most = self.tree.children(k).iter().filter(|&&c| self.tree.is_dir(c) && !r.nodes.contains(&c)).map(|&c| self.size(&r, c)).max();
                    self.tree.is_dir(k) && self.size(&r, k) > 0 && most.unwrap_or(0) < self.size(&r, k) / 10 * 9
                }
                Kind::Cleanable => self.offered(k).is_ok(),
            };
            if wanted {
                found.push(k);
            }
        });
        Ok(self.listed(&r, found, q.limit))
    }

    fn about(&self, id: u32, lang: Lang) -> Result<Value, String> {
        let d = self.detail(id).map_err(|_| NO_ID)?;
        let r = self.removed.read().unwrap();
        let mut inside: Vec<u32> = self.tree.children(id).iter().copied().filter(|k| !r.nodes.contains(k)).collect();
        inside.sort_by_key(|&k| (Reverse(self.size(&r, k)), k));
        let say = |t: &Text| if lang == Lang::Es { t.es.clone() } else { t.en.clone() };
        let known = self.describe(id, d.row.size);
        Ok(json!({
            "id": id,
            "path": d.path,
            "bytes": d.row.size,
            "folder": self.tree.is_dir(id),
            "files": d.files,
            "newest": known.newest,
            "types": known.types,
            "items_inside": inside.len(),
            "largest_inside": inside.iter().take(ROWS).map(|&k| self.brief(&r, k, false)).collect::<Vec<_>>(),
            "verdict": self.verdict(id),
            "bytes_inside_by_verdict": d.mix,
            "why": d.rule.map(|t| json!({"what": say(&t.title), "if_deleted": say(&t.effect), "to_get_it_back": t.regen.as_ref().map(say)})),
            "days_without_changes": d.idle_days,
            "earlier_analysis": d.advice,
            "only_in_the_cloud": d.row.cloud,
            "could_not_be_read": d.row.unreadable,
            "protected": self.set.guard().blocks(&self.tree.path(id)),
        }))
    }

    /// Verdict and rule of an item that can be marked by itself, or why it cannot.
    fn offered(&self, id: u32) -> Result<(Verdict, String), &'static str> {
        if self.tree.entry(id).flags & flags::CLOUD != 0 {
            return Err("It is only in the cloud and takes no space here.");
        }
        if let Some(h) = self.by_node.get(&id).map(|&i| &self.hits[i]) {
            return match h.verdict {
                _ if h.cloud => Err("It is only in the cloud and takes no space here."),
                Verdict::Keep => Err("Its verdict is \"keep\"."),
                v => Ok((v, self.set.rules[h.rule as usize].id.clone())),
            };
        }
        if self.hit_of(id).is_some() {
            return Err("It is inside a larger item that has a verdict. Only that one can be proposed.");
        }
        if self.mix.contains_key(&id) {
            return Err("It is not one item: it contains items with their own verdict. Look for the cleanable ones inside.");
        }
        match self.advice.read().unwrap().get(&id).map(|a| a.risk) {
            Some(Risk::Review) => Ok((Verdict::Review, AI_RULE.into())),
            Some(Risk::Keep) => Err("An earlier analysis says it should be kept."),
            None => Err("Nothing recognizes it, so the app does not offer it. The person can look at it, or use the button that explains unclassified folders."),
        }
    }

    fn propose(&self, ids: &[u32], proposed: &mut Vec<Proposed>) -> Result<Value, String> {
        if ids.is_empty() || ids.len() > MOST {
            return Err(format!("Give from 1 to {MOST} ids."));
        }
        let (mut shown, mut refused) = (Vec::new(), Vec::new());
        for &id in ids {
            match self.known(id).map_err(|_| NO_ID).and_then(|id| self.offered(id)) {
                Ok((verdict, rule)) => {
                    let path = self.tree.path(id);
                    let size = self.size(&self.removed.read().unwrap(), id);
                    if !proposed.iter().any(|p| p.id == id) {
                        proposed.push(Proposed { id, size, verdict, rule, synced: check::is_synced(&path), path });
                    }
                    shown.push(id);
                }
                Err(why) => refused.push(json!({"id": id, "why": why})),
            }
        }
        Ok(json!({"shown_to_the_person": shown, "not_accepted": refused}))
    }
}
