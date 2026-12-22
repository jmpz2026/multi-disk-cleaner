//! Walks the scanned tree once and reports the largest pieces that have a verdict.

use crate::env::Env;
use crate::protected::{Guard, Protected};
use crate::rule::{Check, Rule, Verdict};
use crate::winapp2::{Import, Mode, Target};
use crate::{maven, paths, winapp2};
use mdc_scanner::tree::{flags, Tree};
use std::collections::HashMap;
use std::rc::Rc;

/// Deeper trees are left alone instead of risking the stack.
const MAX_DEPTH: usize = 512;
const DAY: u64 = 24 * 3600 * 10_000_000;

/// One file or folder with a verdict. Hits never overlap, so their sizes can be added.
#[derive(Clone, Debug)]
pub struct Hit {
    pub node: u32,
    /// Index in `RuleSet::rules`.
    pub rule: u32,
    pub verdict: Verdict,
    /// Some content lives only in the cloud. Deleting it deletes the cloud copy.
    pub cloud: bool,
    /// Part of the folder could not be read.
    pub incomplete: bool,
    /// For build folders: last change of the project around it, as FILETIME. 0 otherwise.
    pub project_mtime: u64,
}

#[derive(Clone, Copy)]
enum Action {
    /// The node itself matches the rule.
    Match(usize),
    /// Files below match by mask.
    Files(usize),
    /// Files below must stay.
    Exclude(usize),
}

#[derive(Default)]
struct Step {
    names: HashMap<String, usize>,
    globs: Vec<(String, usize)>,
    actions: Vec<Action>,
}

pub struct RuleSet {
    pub rules: Vec<Rule>,
    guard: Protected,
    steps: Vec<Step>,
    targets: Vec<Target>,
    excluded: Vec<Target>,
    by_name: HashMap<String, Vec<usize>>,
    /// Application data, where a `node_modules` belongs to an installed program.
    app_data: Vec<String>,
    profile: Vec<String>,
}

impl RuleSet {
    pub fn new(env: &Env, rules: Vec<Rule>, extra: Import) -> Result<RuleSet, String> {
        let mut s = RuleSet {
            guard: Protected::new(env),
            steps: vec![Step::default()],
            targets: Vec::new(),
            excluded: Vec::new(),
            by_name: HashMap::new(),
            app_data: ["appdata", "localappdata", "locallowappdata", "programdata"]
                .iter()
                .flat_map(|v| env.var(v).to_vec())
                .collect(),
            profile: env.var("userprofile").to_vec(),
            rules,
        };
        for i in 0..s.rules.len() {
            for p in s.rules[i].paths.clone() {
                let full = env.expand(&p).ok_or_else(|| format!("rule {}: bad path {p}", s.rules[i].id))?;
                for f in full {
                    s.add(&f, Action::Match(i));
                }
            }
            if let Some(d) = &s.rules[i].dir {
                s.by_name.entry(d.to_lowercase()).or_default().push(i);
            }
        }
        for t in extra.targets {
            let a = if t.whole_dir() { Action::Match(t.rule) } else { Action::Files(s.targets.len()) };
            s.add(&t.dir.clone(), a);
            s.targets.push(t);
        }
        for t in extra.excluded {
            s.add(&t.dir.clone(), Action::Exclude(s.excluded.len()));
            s.excluded.push(t);
        }
        s.rules.extend(extra.rules);
        Ok(s)
    }

    pub fn guard(&self) -> &Protected {
        &self.guard
    }

    fn add(&mut self, path: &str, a: Action) {
        let mut at = 0;
        for part in path.split('\\') {
            let known = match paths::is_glob(part) {
                true => self.steps[at].globs.iter().find(|(g, _)| g == part).map(|x| x.1),
                false => self.steps[at].names.get(part).copied(),
            };
            at = known.unwrap_or_else(|| {
                let new = self.steps.len();
                self.steps.push(Step::default());
                match paths::is_glob(part) {
                    true => self.steps[at].globs.push((part.into(), new)),
                    false => {
                        self.steps[at].names.insert(part.into(), new);
                    }
                }
                new
            });
        }
        self.steps[at].actions.push(a);
    }

    fn advance(&self, from: &[usize], name: &str) -> Vec<usize> {
        let mut out = Vec::new();
        for &s in from {
            let s = &self.steps[s];
            out.extend(s.names.get(name));
            out.extend(s.globs.iter().filter(|(g, _)| paths::glob(g, name)).map(|x| x.1));
        }
        out
    }

    /// Own rules beat imported ones. Among own rules the most cautious wins.
    fn stronger(&self, a: Option<usize>, b: usize) -> Option<usize> {
        let Some(a) = a else { return Some(b) };
        let rank = |i: usize| (!self.rules[i].external, self.rules[i].verdict);
        Some(if rank(b) > rank(a) { b } else { a })
    }
}

/// What a folder passes down to its children.
#[derive(Clone)]
struct Ctx {
    steps: Vec<usize>,
    /// Masks that reach every level below.
    masks: Rc<Vec<Action>>,
    /// Masks for direct children only.
    here: Rc<Vec<Action>>,
    inherited: Option<usize>,
    /// Folder names such as `node_modules` count as project output here.
    projects: bool,
}

/// What a child reports up.
#[derive(Clone, Copy, Default)]
struct Below {
    blocked: bool,
    cloud: bool,
    incomplete: bool,
    newest: u64,
}

struct Walk<'a> {
    set: &'a RuleSet,
    tree: &'a Tree,
    read: &'a dyn Fn(&str) -> Option<String>,
    now: u64,
    hits: Vec<Hit>,
}

/// `now` is a FILETIME. `read` returns the text of a small file and is used for Maven markers.
pub fn classify(set: &RuleSet, tree: &Tree, now: u64, read: &(dyn Fn(&str) -> Option<String> + Sync)) -> Vec<Hit> {
    // The recursion follows folder depth, so it gets a stack sized for MAX_DEPTH.
    std::thread::scope(|s| {
        let run = || {
            let mut w = Walk { set, tree, read, now, hits: Vec::new() };
            w.start();
            w.hits
        };
        let t = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, run).expect("thread");
        t.join().expect("classify")
    })
}

impl Walk<'_> {
    fn start(&mut self) {
        let Some(root) = paths::resolve(self.tree.name(0)) else { return };
        let mut ctx =
            Ctx { steps: vec![0], masks: Rc::default(), here: Rc::default(), inherited: None, projects: true };
        // Scanning a subfolder must give the same answer as scanning the drive.
        let ends: Vec<usize> = root.match_indices('\\').map(|x| x.0).collect();
        for end in ends {
            let up = &root[..end];
            if self.set.guard.at(up) == Some(Guard::Tree) {
                return;
            }
            let name = up.rsplit('\\').next().unwrap_or(up);
            let steps = self.set.advance(&ctx.steps, name);
            let own = self.own(&ctx, &steps, name, up, true);
            ctx = self.enter(&ctx, steps, own, up);
        }
        let name = root.rsplit('\\').next().unwrap_or(&root).to_string();
        let mut path = root;
        self.visit(0, &name, &mut path, &ctx, 0);
    }

    /// Rule for a node from fixed places, masks and its parent.
    fn own(&self, ctx: &Ctx, steps: &[usize], name: &str, path: &str, is_dir: bool) -> Option<usize> {
        let set = self.set;
        let mut own = ctx.inherited;
        for a in steps.iter().flat_map(|&s| &set.steps[s].actions) {
            if let Action::Match(r) = *a {
                // An imported entry never claims a personal folder or one above it.
                let broad = set.rules[r].external && (set.guard.at(path).is_some() || set.guard.is_above(path));
                if !broad {
                    own = set.stronger(own, r);
                }
            }
        }
        if !is_dir && !winapp2::is_personal_name(name) {
            for a in ctx.masks.iter().chain(ctx.here.iter()) {
                if let Action::Files(t) = *a {
                    let t = &set.targets[t];
                    if t.masks.iter().any(|m| paths::glob(m, name)) {
                        own = set.stronger(own, t.rule);
                    }
                }
            }
        }
        own
    }

    fn enter(&self, ctx: &Ctx, steps: Vec<usize>, own: Option<usize>, path: &str) -> Ctx {
        let set = self.set;
        let (mut masks, mut here) = (ctx.masks.clone(), Vec::new());
        // Masks do not go down into folders such as `Sessions` or `File System`.
        let name = path.rsplit('\\').next().unwrap_or(path);
        if !masks.is_empty() && winapp2::is_personal_name(name) {
            Rc::make_mut(&mut masks).retain(|a| !matches!(a, Action::Files(_)));
        }
        for a in steps.iter().flat_map(|&s| &set.steps[s].actions) {
            let mode = match *a {
                Action::Match(_) => continue,
                Action::Files(t) => set.targets[t].mode,
                Action::Exclude(t) => set.excluded[t].mode,
            };
            match mode {
                Mode::Here => here.push(*a),
                Mode::Recurse => Rc::make_mut(&mut masks).push(*a),
            }
        }
        // Programs keep their own node_modules in application data, in dot folders of the
        // profile (.vscode\extensions) and in resources\app.
        let dot = path.rsplit_once('\\').is_some_and(|(up, n)| n.starts_with('.') && set.profile.iter().any(|p| p == up));
        let app = path.ends_with(r"\resources\app") || set.app_data.iter().any(|p| p == path);
        Ctx {
            steps,
            masks,
            here: Rc::new(here),
            inherited: own.filter(|&r| {
                let x = &set.rules[r];
                x.partial && (x.min_age_days == 0 || ctx.inherited != own)
            }),
            projects: ctx.projects && !dot && !app,
        }
    }

    /// Rules that look for a folder name next to certain files.
    fn project_rule(&self, node: u32, name: &str) -> Option<usize> {
        let rules = self.set.by_name.get(name)?;
        let parent = self.tree.entry(node).parent;
        if node == 0 {
            return None;
        }
        let any = |dir: u32, list: &[String]| {
            let kids = self.tree.children(dir);
            kids.iter().any(|&k| {
                let n = self.tree.name(k).to_lowercase();
                list.iter().any(|p| paths::glob(&p.to_lowercase(), &n))
            })
        };
        let mut best = None;
        for &r in rules {
            let x = &self.set.rules[r];
            if (x.sibling.is_empty() || any(parent, &x.sibling))
                && (x.child.is_empty() || any(node, &x.child))
                && (x.no_sibling.is_empty() || !any(parent, &x.no_sibling))
            {
                best = self.set.stronger(best, r);
            }
        }
        best
    }

    fn project_mtime(&self, node: u32) -> u64 {
        let kids = self.tree.children(self.tree.entry(node).parent);
        let own = |&&k: &&u32| !self.set.by_name.contains_key(&self.tree.name(k).to_lowercase());
        kids.iter().filter(own).map(|&k| self.tree.entry(k).mtime).max().unwrap_or(0)
    }

    fn is_manual_artifact(&self, node: u32) -> bool {
        let files = self.tree.children(node).iter().filter(|&&k| !self.tree.is_dir(k));
        let names: Vec<String> = files.map(|&k| self.tree.name(k).to_lowercase()).collect();
        if names.is_empty() {
            return false;
        }
        let marker = (self.read)(&format!("{}\\_remote.repositories", self.tree.path(node)));
        maven::is_local(&names, marker.as_deref())
    }

    fn visit(&mut self, node: u32, name: &str, path: &mut String, ctx: &Ctx, depth: usize) -> Below {
        let set = self.set;
        let e = *self.tree.entry(node);
        let is_dir = self.tree.is_dir(node);
        let mut below = Below {
            cloud: e.flags & flags::CLOUD != 0,
            incomplete: e.flags & flags::UNREADABLE != 0,
            newest: e.mtime,
            ..Default::default()
        };
        let guard = set.guard.at(path);
        if guard == Some(Guard::Tree) || depth > MAX_DEPTH {
            below.blocked = true;
            return below;
        }
        below.blocked = guard.is_some();
        if e.flags & flags::LINK != 0 {
            return below; // its content is somewhere else
        }
        let excluded = |a: &Action| matches!(*a, Action::Exclude(t) if set.excluded[t].masks.iter().any(|m| paths::glob(m, name)));
        if !is_dir && ctx.masks.iter().chain(ctx.here.iter()).any(excluded) {
            below.blocked = true;
            return below;
        }

        let steps = set.advance(&ctx.steps, name);
        let mut own = self.own(ctx, &steps, name, path, is_dir);
        let mut project = false;
        if is_dir && ctx.projects {
            if let Some(r) = self.project_rule(node, name) {
                own = set.stronger(own, r);
                project = own == Some(r);
            }
        }
        if let Some(r) = own {
            let rule = &set.rules[r];
            let manual = is_dir && rule.check == Some(Check::Maven) && self.is_manual_artifact(node);
            if rule.verdict == Verdict::Keep || manual {
                below.blocked = true;
                self.push(node, r, Verdict::Keep, below, 0);
                return below;
            }
        }

        let first = self.hits.len();
        if is_dir {
            let inner = self.enter(ctx, steps, own, path);
            let len = path.len();
            for &k in self.tree.children(node) {
                let n = self.tree.name(k).to_lowercase();
                path.push('\\');
                path.push_str(&n);
                let b = self.visit(k, &n, path, &inner, depth + 1);
                path.truncate(len);
                below.blocked |= b.blocked;
                below.cloud |= b.cloud;
                below.incomplete |= b.incomplete;
                below.newest = below.newest.max(b.newest);
            }
        }
        let Some(r) = own else { return below };
        let rule = &set.rules[r];
        let age = u64::from(rule.min_age_days) * DAY;
        if below.blocked || (age > 0 && below.newest.saturating_add(age) > self.now) {
            return below;
        }
        self.hits.truncate(first); // the whole folder replaces what was found inside
        let verdict = if below.cloud || below.incomplete { rule.verdict.max(Verdict::Review) } else { rule.verdict };
        let mtime = if project { self.project_mtime(node) } else { 0 };
        self.push(node, r, verdict, below, mtime);
        below
    }

    fn push(&mut self, node: u32, rule: usize, verdict: Verdict, b: Below, project_mtime: u64) {
        self.hits.push(Hit { node, rule: rule as u32, verdict, cloud: b.cloud, incomplete: b.incomplete, project_mtime });
    }
}
