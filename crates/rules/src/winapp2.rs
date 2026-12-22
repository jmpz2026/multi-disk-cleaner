//! Imports the file entries of `Winapp2.ini`. Everything enters as "review".
//! Registry keys are ignored. An entry we do not fully understand is dropped and counted.

use crate::env::Env;
use crate::paths::{self, glob, is_glob, normalize};
use crate::protected::{Guard, Protected};
use crate::rule::{Rule, Text, Verdict};
use windows_sys::Win32::System::Registry::*;

/// What the importer asks the machine.
pub trait Probe {
    fn registry(&self, key: &str) -> bool;
    /// `path` is normalized and may hold wildcards.
    fn exists(&self, path: &str) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Files directly in the folder.
    Here,
    /// Files in the folder and below.
    Recurse,
}

/// Files to match: `masks` inside `dir`.
#[derive(Clone, Debug)]
pub struct Target {
    pub rule: usize,
    pub dir: String,
    pub masks: Vec<String>,
    pub mode: Mode,
}

impl Target {
    pub fn whole_dir(&self) -> bool {
        self.mode == Mode::Recurse && self.masks.iter().any(|m| m == "*" || m == "*.*")
    }
}

#[derive(Default)]
pub struct Import {
    pub rules: Vec<Rule>,
    pub targets: Vec<Target>,
    /// Things an entry says must stay.
    pub excluded: Vec<Target>,
    pub stats: Stats,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub entries: usize,
    pub imported: usize,
    pub not_installed: usize,
    pub personal: usize,
    pub registry_only: usize,
    /// Every path is protected, for example inside Program Files.
    pub protected: usize,
    pub not_understood: usize,
}

/// Words in an entry name or path that point to data nobody can regenerate.
const PERSONAL: &[&str] = &[
    "password", "login", "logins", "cookie", "session", "history", "autofill", "web data", "bookmark", "favorite",
    "web storage", "local storage", "indexeddb", "form history", "formhistory", "places.sqlite", "key4.db", "cert9.db",
    "credential", "token", "wallet", "savegame", "save game", "saved game", "saves", "backup", "pinned tabs", "sync data",
    "sticky notes", "drafts", "progressive web app", "extension", "account", "webappsstore", "recovery", "restore", "\\file system", "saved connection", "screenshot", "snaps", "replay",
];

/// Wide masks such as `*-journal` also reach files like `Login Data-journal`, so the engine
/// checks each file and folder name too. `name` is lowercase.
pub fn is_personal_name(name: &str) -> bool {
    PERSONAL.iter().any(|w| name.contains(w.trim_start_matches('\\')))
}

fn is_browser(section: &str, lang: &str, files: &[&str]) -> bool {
    let n: u32 = lang.parse().unwrap_or(0);
    section.to_lowercase().contains("web browser")
        || matches!(n, 3005 | 3006 | 3026..=3044)
        || files.iter().any(|f| f.to_lowercase().contains("\\user data"))
}

/// Browsers hold mostly personal data, so there only clearly disposable entries pass.
fn is_personal(name: &str, browser: bool, files: &[&str]) -> bool {
    let name = name.to_lowercase();
    if browser && !["cache", "telemetry", "crash", "logs"].iter().any(|w| name.contains(w)) {
        return true;
    }
    PERSONAL.iter().any(|w| name.contains(w) || files.iter().any(|f| f.to_lowercase().contains(w)))
}

/// `dir|mask;mask|FLAG`. The outer `None` means the text is not understood.
fn target(env: &Env, text: &str, rule: usize) -> Option<Vec<Target>> {
    let mut it = text.split('|');
    let dir = it.next()?.trim();
    let masks: Vec<String> =
        it.next()?.split(';').map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty()).collect();
    let mode = match it.next().map(str::trim) {
        None | Some("") => Mode::Here,
        Some("RECURSE" | "REMOVESELF") => Mode::Recurse,
        Some(_) => return None,
    };
    if it.next().is_some() || masks.is_empty() || masks.iter().any(|m| m.contains(['\\', '/', '%'])) {
        return None;
    }
    let dirs = env.expand(dir)?;
    Some(dirs.into_iter().map(|dir| Target { rule, dir, masks: masks.clone(), mode }).collect())
}

/// `FILE|dir\|mask`, `PATH|dir\|mask` or `REG|key`.
fn exclusion(env: &Env, text: &str, rule: usize) -> Option<Vec<Target>> {
    let (kind, rest) = text.split_once('|')?;
    match kind {
        "REG" => Some(Vec::new()),
        "FILE" | "PATH" => {
            let full = if rest.contains('|') { rest.to_string() } else { format!("{rest}|*") };
            let mut t = target(env, &full, rule)?;
            if kind == "PATH" {
                t.iter_mut().for_each(|t| t.mode = Mode::Recurse);
            }
            Some(t)
        }
        _ => None,
    }
}

/// True if the folder or one of its parents is off limits, or if it is too broad to trust.
fn refused(p: &Protected, t: &Target) -> bool {
    let everything = t.masks.iter().any(|m| m == "*" || m == "*.*");
    if (everything || t.mode == Mode::Recurse) && (p.at(&t.dir).is_some() || p.is_above(&t.dir)) {
        return true;
    }
    let mut d = t.dir.as_str();
    loop {
        if !is_glob(d) && p.at(d) == Some(Guard::Tree) {
            return true;
        }
        match d.rsplit_once('\\') {
            Some((up, _)) => d = up,
            None => return false,
        }
    }
}

/// `first_rule` is the index the first imported rule will have in the final list.
pub fn import(text: &str, env: &Env, guard: &Protected, probe: &dyn Probe, first_rule: usize) -> Import {
    let mut out = Import::default();
    let mut name = "";
    let mut keys: Vec<(&str, &str)> = Vec::new();
    for line in text.lines().map(str::trim).chain(["[]"]) {
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(n) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if !name.is_empty() {
                entry(&mut out, name, &keys, env, guard, probe, first_rule);
            }
            name = n;
            keys.clear();
        } else {
            // A line without '=' reaches `entry` as an unknown key.
            keys.push(line.split_once('=').unwrap_or((line, "")));
        }
    }
    out
}

fn entry(out: &mut Import, name: &str, keys: &[(&str, &str)], env: &Env, guard: &Protected, probe: &dyn Probe, first: usize) {
    out.stats.entries += 1;
    let (mut files, mut detect, mut excluded) = (Vec::new(), Vec::new(), Vec::new());
    let (mut section, mut lang, mut warning) = ("", "", "");
    for &(k, v) in keys {
        match k.trim_end_matches(|c: char| c.is_ascii_digit()) {
            "FileKey" => files.push(v),
            "Detect" => detect.push((true, v)),
            "DetectFile" => detect.push((false, v)),
            "ExcludeKey" => excluded.push(v),
            "Section" => section = v,
            "LangSecRef" => lang = v,
            "Warning" => warning = v,
            "RegKey" | "Default" => {}
            _ => {
                out.stats.not_understood += 1;
                return;
            }
        }
    }
    if files.is_empty() {
        out.stats.registry_only += 1;
        return;
    }
    if is_personal(name, is_browser(section, lang, &files), &files) {
        out.stats.personal += 1;
        return;
    }
    let rule = first + out.rules.len();
    let targets: Option<Vec<_>> = files.iter().map(|f| target(env, f, rule)).collect();
    let keep: Option<Vec<_>> = excluded.iter().map(|x| exclusion(env, x, rule)).collect();
    let (Some(targets), Some(keep)) = (targets, keep) else {
        out.stats.not_understood += 1;
        return;
    };
    let targets: Vec<Target> = targets.into_iter().flatten().filter(|t| !refused(guard, t)).collect();
    if targets.is_empty() {
        out.stats.protected += 1;
        return;
    }
    let present = |&(reg, v): &(bool, &str)| {
        if reg {
            return probe.registry(v);
        }
        env.expand(v).is_some_and(|p| p.iter().any(|p| probe.exists(p)))
    };
    let installed = detect.is_empty() || detect.iter().any(present);
    if !installed {
        out.stats.not_installed += 1;
        return;
    }
    let title = name.trim_end_matches('*').trim();
    let mut effect = Text {
        es: "Regla de la comunidad (Winapp2), sin verificar. Comprueba el contenido antes de borrarlo.".into(),
        en: "Community rule (Winapp2), not verified. Check the contents before deleting.".into(),
    };
    if !warning.is_empty() {
        effect.es = format!("{} {warning}", effect.es);
        effect.en = format!("{} {warning}", effect.en);
    }
    out.stats.imported += 1;
    out.targets.extend(targets);
    out.excluded.extend(keep.into_iter().flatten());
    out.rules.push(Rule {
        id: format!("winapp2:{title}"),
        verdict: Verdict::Review,
        title: Text { es: title.into(), en: title.into() },
        effect,
        regen: None,
        command: None,
        paths: Vec::new(),
        dir: None,
        sibling: Vec::new(),
        no_sibling: Vec::new(),
        child: Vec::new(),
        partial: true,
        min_age_days: 0,
        check: None,
        external: true,
    });
}

/// Asks the real registry and disk. Read only.
pub struct System;

impl Probe for System {
    fn registry(&self, key: &str) -> bool {
        let (path, value) = key.split_once('|').map_or((key, None), |(p, v)| (p, Some(v)));
        let Some((hive, sub)) = path.split_once('\\') else { return false };
        let hive = match hive.to_uppercase().as_str() {
            "HKCU" | "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
            "HKLM" | "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
            "HKCR" | "HKEY_CLASSES_ROOT" => HKEY_CLASSES_ROOT,
            "HKU" | "HKEY_USERS" => HKEY_USERS,
            _ => return false,
        };
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let sub = wide(sub);
        [KEY_WOW64_64KEY, KEY_WOW64_32KEY].iter().any(|view| unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(hive, sub.as_ptr(), 0, KEY_READ | view, &mut h) != 0 {
                return false;
            }
            let null = std::ptr::null_mut();
            let ok = value.is_none_or(|v| RegQueryValueExW(h, wide(v).as_ptr(), null as _, null as _, null as _, null as _) == 0);
            RegCloseKey(h);
            ok
        })
    }

    fn exists(&self, path: &str) -> bool {
        let mut found = vec![String::new()];
        for part in path.split('\\') {
            let mut next = Vec::new();
            for base in &found {
                if !paths::is_glob(part) {
                    let p = format!("{base}{part}\\");
                    let file = p.trim_end_matches('\\');
                    if std::path::Path::new(if base.is_empty() { p.as_str() } else { file }).exists() {
                        next.push(p);
                    }
                } else if let Ok(dir) = std::fs::read_dir(base) {
                    let names = dir.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase());
                    next.extend(names.filter(|n| glob(part, n)).map(|n| format!("{base}{n}\\")));
                }
            }
            if next.is_empty() {
                return false;
            }
            found = next;
        }
        normalize(path).is_some()
    }
}
