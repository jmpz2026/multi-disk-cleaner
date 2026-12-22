use crate::kinds::{self, Kind};
use crate::treemap::{squarify, Rect};
use crate::Error;
use mdc_ai::{Advice, Risk};
use mdc_cleaner::plan::{Outcome, Report, AI_RULE};
use mdc_cleaner::{bin, check, command, prepare, run, Log, Plan, Reason, Selection};
use mdc_dupes::Found;
use mdc_rules::rule::Text;
use mdc_rules::{classify, Hit, RuleSet, Verdict};
use mdc_scanner::tree::{flags, Tree, NONE};
use mdc_scanner::Scan;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock, RwLock};

pub(crate) const DAY: u64 = 24 * 3600 * 10_000_000;
/// Rows of one page, whatever the interface asks for.
const PAGE: usize = 500;
/// Rectangles of one treemap.
const CELLS: usize = 2500;
const HEADER: f64 = 19.0;
/// Smaller items, in square pixels, share one rectangle.
const SMALL: f64 = 140.0;

/// Bytes on disk by verdict.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Mix {
    pub safe: u64,
    pub review: u64,
    pub keep: u64,
}

impl Mix {
    fn slot(&mut self, v: Verdict) -> &mut u64 {
        match v {
            Verdict::Safe => &mut self.safe,
            Verdict::Review => &mut self.review,
            Verdict::Keep => &mut self.keep,
        }
    }
}

#[derive(Serialize)]
pub struct Summary {
    pub scan: u32,
    pub root: String,
    pub fast: bool,
    pub total: u64,
    pub free: u64,
    pub files: u32,
    /// What the scan could see. The rest of the used space is not in the tree.
    pub size: u64,
    pub mix: Mix,
    pub unreadable: usize,
    /// Something was cleaned, so sizes may no longer be exact.
    pub changed: bool,
}

#[derive(Serialize)]
pub struct Row {
    pub id: u32,
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub verdict: Option<Verdict>,
    pub cloud: bool,
    pub unreadable: bool,
}

#[derive(Serialize)]
pub struct Page<T> {
    pub total: usize,
    pub rows: Vec<T>,
}

#[derive(Serialize)]
pub struct Step {
    pub id: u32,
    pub name: String,
}

#[derive(Serialize)]
pub struct RuleText {
    pub title: Text,
    pub effect: Text,
    pub regen: Option<Text>,
}

#[derive(Serialize)]
pub struct Detail {
    pub row: Row,
    pub path: String,
    pub files: u32,
    pub steps: Vec<Step>,
    pub mix: Mix,
    pub rule: Option<RuleText>,
    pub idle_days: Option<u64>,
    /// What the AI said about this folder or the one that holds it. Never a verdict.
    pub advice: Option<Advice>,
}

/// A folder the AI explained.
#[derive(Serialize)]
pub struct Advised {
    pub id: u32,
    pub path: String,
    pub size: u64,
    pub synced: bool,
    pub advice: Advice,
}

#[derive(Serialize)]
pub struct Cell {
    /// `None` for the group of items too small to draw.
    pub id: Option<u32>,
    pub parent: u32,
    pub name: String,
    pub size: u64,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// A folder whose content is drawn inside.
    pub open: bool,
    pub verdict: Option<Verdict>,
    pub mix: Mix,
    pub kind: Kind,
}

#[derive(Serialize)]
pub struct CommandInfo {
    pub line: String,
    pub warning: Text,
}

#[derive(Serialize)]
pub struct Group {
    pub rule: String,
    pub verdict: Verdict,
    pub text: RuleText,
    pub external: bool,
    pub size: u64,
    pub count: usize,
    /// Only if its program is installed.
    pub command: Option<CommandInfo>,
}

#[derive(Serialize)]
pub struct Item {
    pub id: u32,
    pub path: String,
    pub size: u64,
    pub idle_days: Option<u64>,
    /// Deleting it also deletes the cloud copy.
    pub synced: bool,
    /// It exists only in the cloud, so it cannot be cleaned here.
    pub cloud: bool,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Mark {
    pub id: u32,
    pub ack: bool,
}

#[derive(Serialize)]
pub struct PlanItem {
    pub path: String,
    pub verdict: Verdict,
    pub size: u64,
    pub synced: bool,
    pub effect: Text,
    /// Offered because of an AI answer, not a rule.
    pub ai: bool,
    /// For duplicates, an identical file that stays.
    pub copy: Option<String>,
}

#[derive(Serialize)]
pub struct Refused {
    pub path: String,
    pub reason: Reason,
}

#[derive(Serialize)]
pub struct PlanView {
    /// Works once. Preparing again replaces it.
    pub token: u64,
    pub items: Vec<PlanItem>,
    pub refused: Vec<Refused>,
    pub commands: Vec<CommandInfo>,
    pub size: u64,
}

#[derive(Clone, Serialize)]
pub struct Done {
    pub what: String,
    pub size: u64,
    pub outcome: Outcome,
}

#[derive(Serialize)]
pub struct Cleaned {
    pub done: Vec<Done>,
    /// The cleanup stopped early.
    pub error: Option<String>,
}

/// What a cleanup took out of the tree, which itself never changes.
#[derive(Default)]
pub(crate) struct Removed {
    pub(crate) nodes: HashSet<u32>,
    less: HashMap<u32, u64>,
    mix: HashMap<u32, Mix>,
    changed: bool,
}

pub struct Session {
    scan: u32,
    fast: bool,
    pub(crate) set: RuleSet,
    pub(crate) tree: Tree,
    pub(crate) hits: Vec<Hit>,
    pub(crate) by_node: HashMap<u32, usize>,
    pub(crate) mix: HashMap<u32, Mix>,
    unreadable: usize,
    now: u64,
    kinds: OnceLock<Vec<Kind>>,
    pub(crate) removed: RwLock<Removed>,
    pub(crate) advice: RwLock<HashMap<u32, Advice>>,
    pub(crate) copies: RwLock<Option<Found>>,
    plan: Mutex<(u64, Option<Plan>)>,
}

impl Session {
    /// `now` is a FILETIME.
    pub fn new(set: RuleSet, scan: Scan, fast: bool, now: u64) -> Session {
        let tree = scan.tree;
        let hits = classify(&set, &tree, now, &|p| std::fs::read_to_string(p).ok());
        let by_node = hits.iter().enumerate().map(|(i, h)| (h.node, i)).collect();
        let mut mix: HashMap<u32, Mix> = HashMap::new();
        for h in &hits {
            let mut i = h.node;
            while i != NONE {
                *mix.entry(i).or_default().slot(h.verdict) += tree.entry(h.node).alloc;
                i = tree.entry(i).parent;
            }
        }
        let unreadable = scan.unreadable.len();
        Session {
            scan: 0,
            fast,
            set,
            tree,
            hits,
            by_node,
            mix,
            unreadable,
            now,
            kinds: OnceLock::new(),
            removed: RwLock::default(),
            advice: RwLock::default(),
            copies: RwLock::default(),
            plan: Mutex::default(),
        }
    }

    pub(crate) fn numbered(mut self, scan: u32) -> Session {
        self.scan = scan;
        self
    }

    pub fn scan(&self) -> u32 {
        self.scan
    }

    pub(crate) fn known(&self, id: u32) -> Result<u32, Error> {
        let r = self.removed.read().unwrap();
        if id as usize >= self.tree.len() || self.gone(&r, id) {
            return Err(Error::NotFound);
        }
        Ok(id)
    }

    /// Cleaned, by itself or with a folder above.
    pub(crate) fn gone(&self, r: &Removed, id: u32) -> bool {
        self.up(id).any(|i| r.nodes.contains(&i))
    }

    /// The node and every folder above it.
    fn up(&self, id: u32) -> impl Iterator<Item = u32> + '_ {
        std::iter::successors(Some(id), |&i| Some(self.tree.entry(i).parent).filter(|&p| p != NONE))
    }

    pub(crate) fn hit_of(&self, id: u32) -> Option<&Hit> {
        self.up(id).find_map(|i| self.by_node.get(&i)).map(|&h| &self.hits[h])
    }

    pub(crate) fn size(&self, r: &Removed, id: u32) -> u64 {
        self.tree.entry(id).alloc.saturating_sub(r.less.get(&id).copied().unwrap_or(0))
    }

    fn live_mix(&self, r: &Removed, id: u32) -> Mix {
        let mut m = self.mix.get(&id).copied().unwrap_or_default();
        if let Some(l) = r.mix.get(&id) {
            m.safe = m.safe.saturating_sub(l.safe);
            m.review = m.review.saturating_sub(l.review);
            m.keep = m.keep.saturating_sub(l.keep);
        }
        m
    }

    fn row(&self, r: &Removed, id: u32) -> Row {
        let f = self.tree.entry(id).flags;
        Row {
            id,
            name: self.tree.name(id).to_string(),
            folder: !self.tree.children(id).is_empty(),
            size: self.size(r, id),
            verdict: self.hit_of(id).map(|h| h.verdict),
            cloud: f & flags::CLOUD != 0,
            unreadable: f & flags::UNREADABLE != 0,
        }
    }

    fn text(&self, rule: u32) -> RuleText {
        let r = &self.set.rules[rule as usize];
        RuleText { title: r.title.clone(), effect: r.effect.clone(), regen: r.regen.clone() }
    }

    fn idle(&self, h: &Hit) -> Option<u64> {
        (h.project_mtime != 0).then(|| self.now.saturating_sub(h.project_mtime) / DAY)
    }

    pub fn summary(&self) -> Summary {
        let r = self.removed.read().unwrap();
        let root = self.tree.name(0).to_string();
        let (total, free) = bin::space(&root).unwrap_or_default();
        Summary {
            scan: self.scan,
            fast: self.fast,
            total,
            free,
            files: self.tree.files(0),
            size: self.size(&r, 0),
            mix: self.live_mix(&r, 0),
            unreadable: self.unreadable,
            changed: r.changed,
            root,
        }
    }

    pub fn children(&self, id: u32, offset: usize, limit: usize) -> Result<Page<Row>, Error> {
        self.known(id)?;
        let r = self.removed.read().unwrap();
        let live: Vec<u32> = self.tree.children(id).iter().copied().filter(|k| !r.nodes.contains(k)).collect();
        let rows = live.iter().skip(offset).take(limit.min(PAGE)).map(|&k| self.row(&r, k)).collect();
        Ok(Page { total: live.len(), rows })
    }

    pub fn detail(&self, id: u32) -> Result<Detail, Error> {
        self.known(id)?;
        let r = self.removed.read().unwrap();
        let hit = self.hit_of(id);
        let mut steps: Vec<Step> =
            self.up(id).map(|i| Step { id: i, name: self.tree.name(i).to_string() }).collect();
        steps.reverse();
        Ok(Detail {
            row: self.row(&r, id),
            path: self.tree.path(id),
            files: self.tree.files(id),
            steps,
            mix: self.live_mix(&r, id),
            rule: hit.map(|h| self.text(h.rule)),
            idle_days: hit.and_then(|h| self.idle(h)),
            advice: {
                let known = self.advice.read().unwrap();
                self.up(id).find_map(|i| known.get(&i).cloned())
            },
        })
    }

    pub fn path(&self, id: u32) -> Result<String, Error> {
        Ok(self.tree.path(self.known(id)?))
    }

    fn only_folder(&self, r: &Removed, id: u32) -> Option<u32> {
        let mut live = self.tree.children(id).iter().copied().filter(|k| !r.nodes.contains(k) && self.size(r, *k) > 0);
        let only = live.next().filter(|_| live.next().is_none())?;
        (!self.tree.children(only).is_empty() && !self.by_node.contains_key(&only)).then_some(only)
    }

    /// Rectangles in whole pixels. Folders come before their content.
    pub fn treemap(&self, id: u32, w: f64, h: f64) -> Result<Vec<Cell>, Error> {
        self.known(id)?;
        let r = self.removed.read().unwrap();
        let kinds = self.kinds.get_or_init(|| kinds::dominant(&self.tree));
        let side = |v: f64| if v.is_finite() { v.clamp(0.0, 16_384.0) } else { 0.0 };
        let mut out = Vec::new();
        // Breadth first: when the limit is reached, only the deepest levels are missing.
        let mut queue = std::collections::VecDeque::from([(id, Rect { x: 0.0, y: 0.0, w: side(w), h: side(h) })]);
        while let Some((parent, area)) = queue.pop_front() {
            if area.area() <= 0.0 {
                continue;
            }
            let mut kids: Vec<(u64, u32)> = self
                .tree
                .children(parent)
                .iter()
                .filter(|k| !r.nodes.contains(k))
                .map(|&k| (self.size(&r, k), k))
                .filter(|k| k.0 > 0)
                .collect();
            kids.sort_unstable_by_key(|&(s, k)| (std::cmp::Reverse(s), k));
            let total: u64 = kids.iter().map(|k| k.0).sum();
            let room = CELLS.saturating_sub(out.len() + 1);
            let big = kids
                .iter()
                .take(room)
                .take_while(|k| k.0 as f64 / total as f64 * area.area() >= SMALL)
                .count();
            let rest: u64 = kids[big..].iter().map(|k| k.0).sum();
            let mut list: Vec<(u64, Option<u32>)> = kids[..big].iter().map(|&(s, k)| (s, Some(k))).collect();
            if rest > 0 && room > 0 {
                let at = list.partition_point(|x| x.0 >= rest);
                list.insert(at, (rest, None));
            }
            let sizes: Vec<f64> = list.iter().map(|x| x.0 as f64).collect();
            for ((size, kid), c) in list.into_iter().zip(squarify(&sizes, area)) {
                // Rounding the edges, not the sizes, keeps neighbours together.
                let (x, y) = (c.x.round(), c.y.round());
                let (cw, ch) = ((c.x + c.w).round() - x, (c.y + c.h).round() - y);
                if cw < 1.0 || ch < 1.0 {
                    continue;
                }
                let hit = kid.and_then(|k| self.hit_of(k));
                let open = kid.is_some_and(|k| !self.tree.children(k).is_empty())
                    && hit.is_none()
                    && cw > 46.0
                    && ch > 44.0
                    && out.len() + 1 < CELLS;
                let (mut kid, mut name) = (kid, kid.map_or(String::new(), |k| self.tree.name(k).to_string()));
                // A folder whose only content is another folder shares its header.
                while let Some(only) = kid.filter(|_| open).and_then(|k| self.only_folder(&r, k)) {
                    name = format!("{name}\\{}", self.tree.name(only));
                    kid = Some(only);
                }
                out.push(Cell {
                    id: kid,
                    parent,
                    name,
                    size,
                    x: x as i32,
                    y: y as i32,
                    w: cw as i32,
                    h: ch as i32,
                    open,
                    verdict: hit.map(|h| h.verdict),
                    mix: if open || hit.is_some() { Mix::default() } else { kid.map_or_else(Mix::default, |k| self.live_mix(&r, k)) },
                    kind: kid.map_or(Kind::Other, |k| kinds[k as usize]),
                });
                if let (true, Some(k)) = (open, kid) {
                    queue.push_back((k, Rect { x: x + 3.0, y: y + HEADER, w: cw - 6.0, h: ch - HEADER - 3.0 }));
                }
            }
        }
        Ok(out)
    }

    fn command(&self, rule: usize) -> Option<CommandInfo> {
        let c = self.set.rules[rule].command?;
        let (program, args) = c.line();
        command::find(program, &std::env::var_os("PATH").unwrap_or_default())?;
        let (es, en) = command::warning(c);
        Some(CommandInfo {
            line: format!("{program} {}", args.join(" ")),
            warning: Text { es: es.into(), en: en.into() },
        })
    }

    /// Live hits of a rule, largest first.
    fn of_rule(&self, r: &Removed, rule: &str) -> Vec<&Hit> {
        let mut v: Vec<&Hit> = self
            .hits
            .iter()
            .filter(|h| self.set.rules[h.rule as usize].id == rule && !r.nodes.contains(&h.node))
            .collect();
        v.sort_by_key(|h| (std::cmp::Reverse(self.tree.entry(h.node).alloc), h.node));
        v
    }

    pub fn groups(&self) -> Vec<Group> {
        let r = self.removed.read().unwrap();
        let mut sums: HashMap<(u32, Verdict), (u64, usize)> = HashMap::new();
        for h in self.hits.iter().filter(|h| !r.nodes.contains(&h.node)) {
            let s = sums.entry((h.rule, h.verdict)).or_default();
            s.0 += self.tree.entry(h.node).alloc;
            s.1 += 1;
        }
        let mut out: Vec<Group> = sums
            .into_iter()
            .map(|((i, verdict), (size, count))| {
                let rule = &self.set.rules[i as usize];
                Group {
                    rule: rule.id.clone(),
                    verdict,
                    text: self.text(i),
                    external: rule.external,
                    size,
                    count,
                    command: self.command(i as usize),
                }
            })
            .collect();
        out.sort_by(|a, b| (a.verdict, b.size, &a.rule).cmp(&(b.verdict, a.size, &b.rule)));
        out
    }

    pub fn items(&self, rule: &str, verdict: Verdict, offset: usize, limit: usize) -> Page<Item> {
        let r = self.removed.read().unwrap();
        let v: Vec<&Hit> = self.of_rule(&r, rule).into_iter().filter(|h| h.verdict == verdict).collect();
        let rows = v.iter().skip(offset).take(limit.min(PAGE)).map(|h| {
            let path = self.tree.path(h.node);
            Item {
                id: h.node,
                size: self.tree.entry(h.node).alloc,
                idle_days: self.idle(h),
                synced: check::is_synced(&path),
                cloud: h.cloud,
                path,
            }
        });
        Page { total: v.len(), rows: rows.collect() }
    }

    /// Items that can be marked as a group. Only "safe" ones can.
    pub fn safe_ids(&self, rule: &str) -> Vec<(u32, u64)> {
        let r = self.removed.read().unwrap();
        let safe = |h: &&Hit| h.verdict == Verdict::Safe && !h.cloud;
        self.of_rule(&r, rule).into_iter().filter(safe).map(|h| (h.node, self.tree.entry(h.node).alloc)).collect()
    }

    pub fn advise(&self, list: Vec<(u32, Advice)>) {
        self.advice.write().unwrap().extend(list);
    }

    /// Largest first.
    pub fn advised(&self) -> Vec<Advised> {
        let r = self.removed.read().unwrap();
        let known = self.advice.read().unwrap();
        let live = known.iter().filter(|(&id, _)| !self.gone(&r, id));
        let mut v: Vec<Advised> = live
            .map(|(&id, advice)| {
                let path = self.tree.path(id);
                Advised { id, size: self.size(&r, id), synced: check::is_synced(&path), path, advice: advice.clone() }
            })
            .collect();
        v.sort_by_key(|a| (std::cmp::Reverse(a.size), a.id));
        v
    }

    /// The list to confirm. Nothing changes on disk.
    pub fn prepare(&self, marks: &[Mark], commands: &[String]) -> Result<PlanView, Error> {
        let removed = self.removed.read().unwrap();
        let advice = self.advice.read().unwrap();
        // The interface cannot offer a folder on its own: Rust must hold a "review" answer for it.
        let by_ai = |s: &Selection| !self.by_node.contains_key(&s.node) && advice.get(&s.node).is_some_and(|a| a.risk == Risk::Review);
        let mut copies = Vec::new();
        let mut rest = Vec::new();
        for m in marks.iter().filter(|m| (m.id as usize) < self.tree.len() && !self.gone(&removed, m.id)) {
            let s = Selection { node: m.id, acknowledged: m.ack };
            match self.copies_of(&removed, m.id) {
                Some(others) => copies.push((s, others)),
                None => rest.push(s),
            }
        }
        let (ai, chosen): (Vec<Selection>, Vec<Selection>) = rest.into_iter().partition(by_ai);
        drop(removed);
        let mut plan = prepare(&self.set, &self.tree, &self.hits, &chosen);
        plan.add_advised(&self.set, &self.tree, &self.hits, &ai);
        plan.add_duplicates(&self.set, &self.tree, &copies);
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut lines = Vec::new();
        for id in commands {
            let known = self.set.rules.iter().position(|r| &r.id == id).and_then(|i| self.command(i));
            let before = plan.commands().len();
            let (Some(info), true) = (known, plan.add_command(&self.set, id, &path)) else {
                return Err(Error::NotFound);
            };
            if plan.commands().len() > before {
                // Show the program that will run, not only its short name.
                let c = &plan.commands()[before];
                let line = format!("{} {}", c.program.display(), c.args().join(" "));
                lines.push(CommandInfo { line, ..info });
            }
        }
        let of_rule = |id: &str| self.set.rules.iter().find(|r| r.id == id).map(|r| r.effect.clone()).unwrap_or_default();
        let effect = |i: &mdc_cleaner::plan::Item| {
            let said = advice.get(&i.node()).filter(|_| i.rule == AI_RULE);
            said.map(|a| Text { es: a.consequence.clone(), en: a.consequence.clone() }).unwrap_or_else(|| of_rule(&i.rule))
        };
        let items: Vec<PlanItem> = plan
            .items()
            .iter()
            .map(|i| PlanItem {
                path: i.path.clone(),
                verdict: i.verdict,
                size: i.alloc,
                synced: i.synced,
                effect: effect(i),
                ai: i.rule == AI_RULE,
                copy: i.copies().first().map(|&c| self.tree.path(c)),
            })
            .collect();
        let refused = plan.refused().iter().map(|(p, r)| Refused { path: p.clone(), reason: r.clone() }).collect();
        let mut slot = self.plan.lock().unwrap();
        slot.0 += 1;
        slot.1 = Some(plan);
        Ok(PlanView { token: slot.0, size: items.iter().map(|i| i.size).sum(), items, refused, commands: lines })
    }

    /// Runs a plan the user has just confirmed. The token stops working even if this fails.
    pub fn clean(
        &self,
        token: u64,
        log: &Path,
        cancel: &AtomicBool,
        each: &mut (dyn FnMut(&Done) + Send),
    ) -> Result<Cleaned, Error> {
        let plan = {
            let mut slot = self.plan.lock().unwrap();
            if slot.0 != token {
                return Err(Error::StalePlan);
            }
            slot.1.take().ok_or(Error::StalePlan)?
        };
        let nodes: HashMap<String, (u32, u64)> =
            plan.items().iter().map(|i| (i.path.clone(), (i.node(), i.alloc))).collect();
        let mut log = Log::open(log).map_err(|e| Error::Other(format!("{}: {e}", log.display())))?;
        let mut done = Vec::new();
        let error = {
            let mut take = |r: &Report| {
                let size = nodes.get(&r.what).map_or(0, |n| n.1);
                let d = Done { what: r.what.clone(), size, outcome: r.outcome.clone() };
                each(&d);
                done.push(d);
            };
            run(plan.confirm(), self.set.guard(), &self.tree, &mut log, cancel, &mut take).err()
        };
        let mut r = self.removed.write().unwrap();
        for d in &done {
            match (&d.outcome, nodes.get(&d.what)) {
                (Outcome::Recycled { .. } | Outcome::NotInBin(_), Some(&(node, size))) => {
                    r.nodes.insert(node);
                    let verdict = self.by_node.get(&node).map(|&h| self.hits[h].verdict);
                    for i in self.up(node) {
                        *r.less.entry(i).or_default() += size;
                        if let Some(v) = verdict {
                            *r.mix.entry(i).or_default().slot(v) += size;
                        }
                    }
                    r.changed = true;
                }
                (Outcome::Partial(_) | Outcome::CommandDone { .. }, _) => r.changed = true,
                _ => {}
            }
        }
        Ok(Cleaned { done, error })
    }
}
