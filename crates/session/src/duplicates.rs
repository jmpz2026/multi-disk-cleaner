//! Files with the same content. The interface gets node numbers; which files are copies is only known here.

use crate::session::{Removed, Session};
use crate::Error;
use mdc_cleaner::check;
use mdc_dupes::{find, Found, Progress};
use serde::Serialize;
use std::cmp::Reverse;

const PAGE: usize = 100;
/// Copies sent for one group. The rest only count.
const COPIES: usize = 200;

#[derive(Serialize)]
pub struct Copy {
    pub id: u32,
    pub path: String,
    pub size: u64,
    /// Unix seconds.
    pub modified: i64,
    pub synced: bool,
}

#[derive(Serialize)]
pub struct CopyGroup {
    /// Bytes freed if only one copy stays.
    pub freed: u64,
    pub count: usize,
    pub files: Vec<Copy>,
}

#[derive(Serialize)]
pub struct Duplicates {
    pub total: usize,
    pub freed: u64,
    /// Files that could not be compared.
    pub unread: usize,
    pub rows: Vec<CopyGroup>,
}

impl Session {
    /// Folders that a rule judged are left out: copies are normal in places like `node_modules`.
    pub fn find_duplicates(&self, least: u64, progress: &Progress) -> Result<(), Error> {
        let skip = |i: u32| self.by_node.contains_key(&i) || self.removed.read().unwrap().nodes.contains(&i);
        let found = find(&self.tree, least, &skip, &|p| self.set.guard().blocks(p), progress);
        *self.copies.write().unwrap() = Some(found.map_err(|_| Error::Cancelled)?);
        Ok(())
    }

    /// Groups that still have two or more copies, with what cleaning one of them frees.
    fn live_copies(&self, removed: &Removed, found: &Found) -> Vec<(u64, Vec<u32>)> {
        let mut out: Vec<(u64, Vec<u32>)> = Vec::new();
        for g in &found.groups {
            let live: Vec<u32> = g.nodes.iter().copied().filter(|&n| !self.gone(removed, n)).collect();
            if live.len() > 1 {
                let sizes = || live.iter().map(|&n| self.tree.entry(n).alloc);
                out.push((sizes().sum::<u64>() - sizes().max().unwrap_or(0), live));
            }
        }
        out.sort_by_key(|g| (Reverse(g.0), g.1[0]));
        out
    }

    /// The groups that free most come first. `None` if nobody has searched yet.
    pub fn duplicates(&self, offset: usize, limit: usize) -> Option<Duplicates> {
        let removed = self.removed.read().unwrap();
        let copies = self.copies.read().unwrap();
        let found = copies.as_ref()?;
        let groups = self.live_copies(&removed, found);
        let row = |(freed, nodes): &(u64, Vec<u32>)| CopyGroup {
            freed: *freed,
            count: nodes.len(),
            files: nodes.iter().take(COPIES).map(|&n| self.copy(n)).collect(),
        };
        Some(Duplicates {
            total: groups.len(),
            freed: groups.iter().map(|g| g.0).sum(),
            unread: found.unread,
            rows: groups.iter().skip(offset).take(limit.min(PAGE)).map(row).collect(),
        })
    }

    fn copy(&self, id: u32) -> Copy {
        let e = self.tree.entry(id);
        let path = self.tree.path(id);
        Copy { id, size: e.alloc, modified: (e.mtime / 10_000_000) as i64 - 11_644_473_600, synced: check::is_synced(&path), path }
    }

    /// The other live files with the same content. `None` if the search did not find any.
    pub(crate) fn copies_of(&self, removed: &Removed, id: u32) -> Option<Vec<u32>> {
        let copies = self.copies.read().unwrap();
        let group = copies.as_ref()?.groups.iter().find(|g| g.nodes.contains(&id))?;
        Some(group.nodes.iter().copied().filter(|&n| n != id && !self.gone(removed, n)).collect())
    }
}
