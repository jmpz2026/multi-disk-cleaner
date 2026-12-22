//! Large folders that no rule knows, described for the AI provider.

use crate::session::Session;
use mdc_ai::Folder;
use mdc_scanner::tree::{flags, NONE};
use std::cmp::Reverse;
use std::collections::HashMap;

/// Smaller folders are not worth asking about.
pub const LEAST: u64 = 100 << 20;
const MOST: usize = 200;
const TYPES: usize = 8;
const CHILDREN: usize = 30;
const NAME: usize = 80;

/// Year and month of a FILETIME.
fn month(t: u64) -> Option<String> {
    let days = (t / super::session::DAY) as i64 - 134_774; // since 1970
    if t == 0 || days < 0 {
        return None;
    }
    // Civil date from a day count, with years that start in March.
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mp = (5 * (doe - (365 * yoe + yoe / 4 - yoe / 100)) + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    Some(format!("{:04}-{m:02}", era * 400 + yoe + i64::from(m <= 2)))
}

impl Session {
    /// The largest first. No folder comes with another one inside it, and none holds anything that a rule
    /// or a protected path covers.
    pub fn unknown(&self, least: u64) -> Vec<Folder> {
        let r = self.removed.read().unwrap();
        let big = |id: u32| {
            let of = self.tree.children(id).iter().copied();
            of.filter(|&k| self.tree.is_dir(k) && self.size(&r, k) >= least && !r.nodes.contains(&k)).collect::<Vec<u32>>()
        };
        let mut found = Vec::new();
        let mut todo = big(0);
        while let Some(id) = todo.pop() {
            if self.by_node.contains_key(&id) {
                continue;
            }
            let inside = big(id);
            // A folder like D:\Games says little. Its content says more.
            let shelf = self.tree.entry(id).parent == 0 && inside.len() > 1;
            if shelf || self.mix.contains_key(&id) || self.set.guard().blocks(&self.tree.path(id)) {
                todo.extend(inside);
            } else {
                found.push(id);
            }
        }
        found.sort_by_key(|&id| (Reverse(self.size(&r, id)), id));
        found.truncate(MOST);
        found.into_iter().map(|id| self.describe(id, self.size(&r, id))).collect()
    }

    pub(crate) fn describe(&self, id: u32, bytes: u64) -> Folder {
        let mut types: HashMap<String, u64> = HashMap::new();
        let mut newest = 0;
        let mut todo = vec![id];
        while let Some(i) = todo.pop() {
            for &k in self.tree.children(i) {
                let e = self.tree.entry(k);
                if e.flags & flags::DIR != 0 {
                    todo.push(k);
                    continue;
                }
                newest = newest.max(e.mtime);
                if let Some((_, x)) = self.tree.name(k).rsplit_once('.').filter(|(_, x)| x.len() <= 12) {
                    *types.entry(x.to_lowercase()).or_default() += e.alloc;
                }
            }
        }
        let mut types: Vec<(String, u64)> = types.into_iter().collect();
        types.sort_by(|a, b| (b.1, &a.0).cmp(&(a.1, &b.0)));
        types.truncate(TYPES);
        let mut children: Vec<u32> = self.tree.children(id).to_vec();
        children.sort_by_key(|&k| (Reverse(self.tree.entry(k).alloc), k));
        debug_assert_ne!(id, NONE);
        Folder {
            id,
            path: self.tree.path(id),
            bytes,
            files: self.tree.files(id),
            newest: month(newest),
            types,
            children: children.iter().take(CHILDREN).map(|&k| self.tree.name(k).chars().take(NAME).collect()).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn months() {
        let at = |unix_days: u64| super::month((unix_days + 134_774) * crate::session::DAY);
        assert_eq!(at(0).as_deref(), Some("1970-01"));
        assert_eq!(at(11_016).as_deref(), Some("2000-02")); // 29 February
        assert_eq!(at(11_017).as_deref(), Some("2000-03"));
        assert_eq!(at(20_453).as_deref(), Some("2025-12")); // 31 December
        assert_eq!(super::month(0), None);
    }
}
