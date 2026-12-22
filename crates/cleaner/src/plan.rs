//! Two steps: `prepare` lists exactly what would happen, `run` only takes that list once confirmed.

use crate::log::{verdict_name, What};
use crate::recycle::{Moved, Recycler};
use crate::{bin, check, command, Log, Reason};
use mdc_rules::rule::Command as Official;
use mdc_rules::{Hit, Protected, RuleSet, Verdict};
use mdc_scanner::tree::{flags, Tree, NONE};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Copy, Debug)]
pub struct Selection {
    pub node: u32,
    /// The user marked this very item, not a group. Needed for "review" and synced items.
    pub acknowledged: bool,
}

#[derive(Clone, Debug)]
pub struct Item {
    node: u32,
    pub path: String,
    pub rule: String,
    pub verdict: Verdict,
    /// Logical size.
    pub size: u64,
    /// Space it takes on disk.
    pub alloc: u64,
    pub files: u32,
    /// Deleting it also deletes the cloud copy.
    pub synced: bool,
    /// Only for duplicates: the copies that stay. One must still be identical when this item is moved.
    copies: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct CommandItem {
    command: Official,
    pub rule: String,
    pub program: PathBuf,
    /// Free space is measured on this drive.
    pub drive: String,
}

impl Item {
    pub fn node(&self) -> u32 {
        self.node
    }

    pub fn copies(&self) -> &[u32] {
        &self.copies
    }
}

impl CommandItem {
    pub fn args(&self) -> &'static [&'static str] {
        self.command.line().1
    }

    pub fn warning(&self) -> (&'static str, &'static str) {
        command::warning(self.command)
    }
}

/// Stands in for a rule when only an AI answer describes the item.
pub const AI_RULE: &str = "ai";

/// Stands in for a rule when the item is a copy of another file.
pub const COPY_RULE: &str = "duplicate";

/// Must be shown whole before calling `confirm`.
#[derive(Default)]
pub struct Plan {
    items: Vec<Item>,
    refused: Vec<(String, Reason)>,
    commands: Vec<CommandItem>,
}

/// A plan the user accepted. There is no other way to make one.
pub struct Confirmed(Plan);

impl Plan {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Selected items that will not be touched.
    pub fn refused(&self) -> &[(String, Reason)] {
        &self.refused
    }

    pub fn commands(&self) -> &[CommandItem] {
        &self.commands
    }

    /// Adds the official command of a rule. False if the rule has none or its program is not installed.
    pub fn add_command(&mut self, set: &RuleSet, rule: &str, path_var: &OsStr) -> bool {
        let Some(r) = set.rules.iter().find(|r| r.id == rule) else { return false };
        let Some(c) = r.command else { return false };
        let Some(program) = command::find(c.line().0, path_var) else { return false };
        if self.commands.iter().all(|x| x.command != c) {
            let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\";
            self.commands.push(CommandItem { command: c, rule: r.id.clone(), program, drive });
        }
        true
    }

    /// Adds folders that no rule knows and an AI answer described. They are always "review", need their own
    /// mark, and must have nothing above or inside that a rule has already judged.
    pub fn add_advised(&mut self, set: &RuleSet, tree: &Tree, hits: &[Hit], chosen: &[Selection]) {
        // Every folder with a hit somewhere below, and the hits themselves.
        let mut around: HashSet<u32> = HashSet::new();
        for h in hits.iter().filter(|_| !chosen.is_empty()) {
            let mut i = h.node;
            while i != NONE && around.insert(i) {
                i = tree.entry(i).parent;
            }
        }
        let judged: HashSet<u32> = hits.iter().map(|h| h.node).collect();
        for s in chosen {
            if s.node as usize >= tree.len() || self.items.iter().any(|i| i.node == s.node) {
                continue;
            }
            let path = tree.path(s.node);
            let above = std::iter::successors(Some(s.node), |&i| Some(tree.entry(i).parent).filter(|&p| p != NONE));
            let no = if around.contains(&s.node) || above.into_iter().any(|i| judged.contains(&i)) {
                Some(Reason::NotOffered)
            } else if set.guard().blocks(&path) {
                Some(Reason::Protected)
            } else if !s.acknowledged {
                Some(Reason::NeedsAcknowledgement)
            } else {
                None
            };
            if let Some(r) = no {
                self.refused.push((path, r));
                continue;
            }
            let e = tree.entry(s.node);
            self.items.push(Item {
                node: s.node,
                synced: check::is_synced(&path),
                path,
                rule: AI_RULE.into(),
                verdict: Verdict::Review,
                size: e.size,
                alloc: e.alloc,
                files: tree.files(s.node),
                copies: Vec::new(),
            });
        }
    }

    /// Adds copies of files, each with every other file of its group. Call it last: a copy only counts as
    /// staying if nothing chosen here or before takes it away.
    pub fn add_duplicates(&mut self, set: &RuleSet, tree: &Tree, chosen: &[(Selection, Vec<u32>)]) {
        let folders: HashSet<u32> = self.items.iter().map(|i| i.node).collect();
        let leaving: HashSet<u32> = folders.iter().copied().chain(chosen.iter().map(|c| c.0.node)).collect();
        let within = |id: u32, set: &HashSet<u32>| {
            std::iter::successors(Some(id), |&i| Some(tree.entry(i).parent).filter(|&p| p != NONE)).any(|i| set.contains(&i))
        };
        let mut seen = HashSet::new();
        for (s, others) in chosen {
            if s.node as usize >= tree.len() || !seen.insert(s.node) {
                continue;
            }
            let path = tree.path(s.node);
            let mut copies = others.clone();
            copies.retain(|&c| (c as usize) < tree.len() && !tree.is_dir(c) && !within(c, &leaving));
            let e = tree.entry(s.node);
            let no = if e.flags & (flags::DIR | flags::LINK) != 0 {
                Some(Reason::NotOffered)
            } else if e.flags & flags::CLOUD != 0 {
                Some(Reason::CloudOnly)
            } else if set.guard().blocks(&path) {
                Some(Reason::Protected)
            } else if within(s.node, &folders) {
                Some(Reason::InsideAnother)
            } else if copies.is_empty() {
                Some(Reason::NoCopyLeft)
            } else if !s.acknowledged {
                Some(Reason::NeedsAcknowledgement)
            } else {
                None
            };
            if let Some(r) = no {
                self.refused.push((path, r));
                continue;
            }
            self.items.push(Item {
                node: s.node,
                synced: check::is_synced(&path),
                path,
                rule: COPY_RULE.into(),
                verdict: Verdict::Review,
                size: e.size,
                alloc: e.alloc,
                files: 1,
                copies,
            });
        }
    }

    /// Call only after the user has accepted this list.
    pub fn confirm(self) -> Confirmed {
        Confirmed(self)
    }
}

pub fn prepare(set: &RuleSet, tree: &Tree, hits: &[Hit], chosen: &[Selection]) -> Plan {
    let by_node: HashMap<u32, &Hit> = hits.iter().map(|h| (h.node, h)).collect();
    let mut plan = Plan::default();
    let mut seen = HashSet::new();
    for s in chosen {
        if !seen.insert(s.node) || s.node as usize >= tree.len() {
            continue;
        }
        let path = tree.path(s.node);
        let Some(h) = by_node.get(&s.node).filter(|h| h.verdict != Verdict::Keep) else {
            plan.refused.push((path, Reason::NotOffered));
            continue;
        };
        let synced = check::is_synced(&path);
        let no = if h.cloud {
            Some(Reason::CloudOnly)
        } else if set.guard().blocks(&path) {
            Some(Reason::Protected)
        } else if (h.verdict != Verdict::Safe || synced) && !s.acknowledged {
            Some(Reason::NeedsAcknowledgement)
        } else {
            None
        };
        if let Some(r) = no {
            plan.refused.push((path, r));
            continue;
        }
        let e = tree.entry(s.node);
        plan.items.push(Item {
            node: s.node,
            path,
            rule: set.rules[h.rule as usize].id.clone(),
            verdict: h.verdict,
            size: e.size,
            alloc: e.alloc,
            files: tree.files(s.node),
            synced,
            copies: Vec::new(),
        });
    }
    plan
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Recycled { bin_path: String },
    Skipped(Reason),
    /// Nothing changed on disk.
    Failed(String),
    /// Some of it is gone from its place. Windows stopped halfway.
    Partial(String),
    /// It is gone and Windows did not say it is in the bin.
    NotInBin(String),
    /// `freed` is the change of free space, which other programs also move.
    CommandDone { code: Option<i32>, freed: i64, output: String },
}

pub struct Report {
    /// Path of the item, or rule of the command.
    pub what: String,
    pub outcome: Outcome,
}

/// Compares a duplicate again with a copy that stays. While the result lives nobody can write to either
/// file, nor move or delete the copy.
fn hold_copy(guard: &Protected, tree: &Tree, item: &Item, cancel: &AtomicBool) -> Result<(File, File, check::Held), Reason> {
    let unreadable = || Reason::Unreadable(item.path.clone());
    let digest = |f: &mut File| mdc_dupes::digest(f, cancel, &mut |_| {});
    let own = mdc_dupes::open(&item.path, mdc_dupes::SHARE_READ | mdc_dupes::SHARE_DELETE);
    let mut own = own.ok().flatten().ok_or_else(unreadable)?;
    let hash = digest(&mut own).map_err(|_| unreadable())?.ok_or(Reason::Cancelled)?;
    for &c in &item.copies {
        // Opened first, so what `check` sees cannot change afterwards.
        let Ok(Some(mut copy)) = mdc_dupes::open(&tree.path(c), mdc_dupes::SHARE_READ) else { continue };
        let Ok(held) = check::check(guard, tree, c) else { continue };
        match digest(&mut copy) {
            Ok(Some(h)) if h == hash => return Ok((own, copy, held)),
            Ok(None) => return Err(Reason::Cancelled),
            _ => {}
        }
    }
    Err(Reason::NoCopyLeft)
}

fn recycle(
    r: &Recycler,
    guard: &Protected,
    tree: &Tree,
    item: &Item,
    added: &mut HashMap<String, (u64, u64)>,
    cancel: &AtomicBool,
) -> Outcome {
    let held = match check::check(guard, tree, item.node) {
        Ok(h) => h,
        Err(e) => return Outcome::Skipped(e),
    };
    let copy = match item.rule == COPY_RULE {
        true => match hold_copy(guard, tree, item, cancel) {
            Ok(c) => Some(c),
            Err(e) => return Outcome::Skipped(e),
        },
        false => None,
    };
    let Some(root) = bin::volume(&item.path) else { return Outcome::Skipped(Reason::NoBin) };
    // What does not fit is deleted forever without any notice, so this is asked every time.
    let mut room = match bin::query(&root) {
        Ok(b) => b,
        Err(e) => return Outcome::Skipped(e),
    };
    // Windows may take a while to count what was just moved.
    let (first, moved_size) = added.entry(root).or_insert((room.used, 0));
    room.used = room.used.max(*first + *moved_size);
    if !room.fits(held.size) {
        return Outcome::Skipped(Reason::BinFull);
    }
    let size = held.size;
    let moved = r.recycle(&item.path);
    drop((held, copy));
    let error = match moved {
        Moved::Yes(bin_path) => {
            *moved_size += size;
            return Outcome::Recycled { bin_path };
        }
        Moved::Skipped(e) => return Outcome::Skipped(e),
        Moved::Error(e) => e,
    };
    match check::check(guard, tree, item.node) {
        Ok(_) => Outcome::Failed(error),
        Err(Reason::Gone) => Outcome::NotInBin(error),
        Err(_) => Outcome::Partial(error),
    }
}

/// Stops before the next action if the log cannot be written. `each` gets every result as it happens.
pub fn run(
    plan: Confirmed,
    guard: &Protected,
    tree: &Tree,
    log: &mut Log,
    cancel: &AtomicBool,
    each: &mut (dyn FnMut(&Report) + Send),
) -> Result<(), String> {
    let plan = plan.0;
    let text = |e: std::io::Error| format!("action log: {e}");
    // The shell needs its own single-threaded COM apartment.
    std::thread::scope(|s| {
        let work = || {
            let shell = Recycler::new().map_err(|e| e.to_string())?;
            let mut added = HashMap::new();
            for i in &plan.items {
                let outcome = if cancel.load(Relaxed) {
                    Outcome::Skipped(Reason::Cancelled)
                } else {
                    let verdict = verdict_name(i.verdict);
                    let id = log
                        .start(&What::Recycle { path: &i.path, rule: &i.rule, verdict, size: i.size, files: i.files })
                        .map_err(text)?;
                    let o = recycle(&shell, guard, tree, i, &mut added, cancel);
                    let ended = log.end(id, &o).map_err(text);
                    if ended.is_err() {
                        each(&Report { what: i.path.clone(), outcome: o });
                        return ended;
                    }
                    o
                };
                each(&Report { what: i.path.clone(), outcome });
            }
            for c in &plan.commands {
                let outcome = if cancel.load(Relaxed) {
                    Outcome::Skipped(Reason::Cancelled)
                } else {
                    let program = c.program.to_string_lossy();
                    let id = log.start(&What::Command { rule: &c.rule, program: &program, args: c.args() }).map_err(text)?;
                    let free = || bin::space(&c.drive).map_or(0, |x| x.1 as i64);
                    let before = free();
                    let o = match command::run(&c.program, c.args(), cancel) {
                        Ok(d) => Outcome::CommandDone { code: d.code, freed: free() - before, output: d.output },
                        Err(e) => Outcome::Failed(e.to_string()),
                    };
                    let ended = log.end(id, &o).map_err(text);
                    if ended.is_err() {
                        each(&Report { what: c.rule.clone(), outcome: o });
                        return ended;
                    }
                    o
                };
                each(&Report { what: c.rule.clone(), outcome });
            }
            Ok(())
        };
        s.spawn(work).join().unwrap_or_else(|_| Err("the cleanup thread stopped unexpectedly".into()))
    })
}
