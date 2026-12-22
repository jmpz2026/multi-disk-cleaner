//! What changed between a past scan, of which only large folders are known, and this one.

use crate::session::Session;
use mdc_scanner::tree::flags;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Smaller folders are not remembered.
pub const KEPT: u64 = 50 << 20;
/// Smaller changes are not worth showing.
pub const LEAST: u64 = 10 << 20;
/// Rows of each kind.
const MOST: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Grown,
    /// It was not remembered: it did not exist, or it was too small.
    New,
    Shrunk,
    Gone,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    /// `None` if it is gone.
    pub id: Option<u32>,
    pub path: String,
    pub kind: Kind,
    pub before: Option<u64>,
    pub after: u64,
}

impl Change {
    fn amount(&self) -> u64 {
        self.after.abs_diff(self.before.unwrap_or(0))
    }
}

#[derive(Serialize)]
pub struct Changes {
    pub before: u64,
    pub after: u64,
    /// The largest change first.
    pub rows: Vec<Change>,
    /// Rows left out because there were too many.
    pub hidden: usize,
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('\\') {
        format!("{dir}{name}")
    } else {
        format!("{dir}\\{name}")
    }
}

impl Session {
    /// The root and every folder of `least` bytes or more, to compare a later scan with them.
    pub fn large_folders(&self, least: u64) -> Vec<(String, u64)> {
        let r = self.removed.read().unwrap();
        let mut out = Vec::new();
        let mut todo = vec![(0, self.tree.name(0).to_string())];
        while let Some((id, path)) = todo.pop() {
            for &k in self.tree.children(id) {
                if self.tree.is_dir(k) && !r.nodes.contains(&k) && self.size(&r, k) >= least {
                    todo.push((k, join(&path, self.tree.name(k))));
                }
            }
            out.push((path, self.size(&r, id)));
        }
        out
    }

    /// `past` is what `large_folders(kept)` gave then. A folder is listed only if the folders
    /// directly inside it do not already explain its change.
    pub fn changes(&self, past: &[(String, u64)], kept: u64, least: u64) -> Changes {
        let r = self.removed.read().unwrap();
        let old: HashMap<String, u64> = past.iter().map(|(p, s)| (p.to_lowercase(), *s)).collect();
        let mut old_inside: HashMap<String, Vec<&(String, u64)>> = HashMap::new();
        for f in past {
            if let Some((dir, _)) = f.0.trim_end_matches('\\').rsplit_once('\\') {
                old_inside.entry(dir.to_lowercase()).or_default().push(f);
            }
        }
        let root = self.tree.name(0).to_string();
        let after = self.size(&r, 0);
        let before = old.get(&root.to_lowercase()).copied().unwrap_or(0);
        let mut rows = Vec::new();
        let mut todo = vec![(0, root, before)];
        while let Some((id, path, before)) = todo.pop() {
            let after = self.size(&r, id);
            let delta = after as i64 - before as i64;
            // How much of the change the folders inside explain. It is a range, because
            // the past size of a folder that was not remembered is only known to be under `kept`.
            let (mut low, mut high) = (0i64, 0i64);
            let mut present = HashSet::new();
            for &k in self.tree.children(id) {
                if !self.tree.is_dir(k) || r.nodes.contains(&k) {
                    continue;
                }
                let (size, inner) = (self.size(&r, k), join(&path, self.tree.name(k)));
                let key = inner.to_lowercase();
                if let Some(&was) = old.get(&key) {
                    low += size as i64 - was as i64;
                    high += size as i64 - was as i64;
                    // An unreadable folder looks empty, which says nothing about its content.
                    if self.tree.entry(k).flags & flags::UNREADABLE == 0 {
                        todo.push((k, inner, was));
                    }
                    present.insert(key);
                } else if size >= kept {
                    low += (size - kept) as i64;
                    high += size as i64;
                    if size - kept >= least {
                        rows.push(Change { id: Some(k), path: inner, kind: Kind::New, before: None, after: size });
                    }
                }
            }
            for (gone, was) in old_inside.get(path.to_lowercase().trim_end_matches('\\')).into_iter().flatten() {
                if !present.contains(&gone.to_lowercase()) {
                    low -= *was as i64;
                    high -= *was as i64;
                    rows.push(Change { id: None, path: gone.clone(), kind: Kind::Gone, before: Some(*was), after: 0 });
                }
            }
            let least = least as i64;
            if delta.abs() >= least && (delta <= low - least || delta >= high + least) {
                let kind = if delta > 0 { Kind::Grown } else { Kind::Shrunk };
                rows.push(Change { id: Some(id), path, kind, before: Some(before), after });
            }
        }
        rows.sort_by(|a, b| (Reverse(a.amount()), &a.path).cmp(&(Reverse(b.amount()), &b.path)));
        let all = rows.len();
        let mut shown: HashMap<Kind, usize> = HashMap::new();
        rows.retain(|c| {
            let n = shown.entry(c.kind).or_default();
            *n += 1;
            *n <= MOST
        });
        Changes { before, after, hidden: all - rows.len(), rows }
    }
}
