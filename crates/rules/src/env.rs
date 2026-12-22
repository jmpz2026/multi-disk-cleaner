//! Known folders of this machine. Tests build their own.

use crate::paths::normalize;
use std::collections::HashMap;
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::*;

pub struct Env {
    /// Lowercase variable name without `%` to normalized paths. `programfiles` has two.
    vars: HashMap<String, Vec<String>>,
    /// Desktop, Documents and similar. Never deleted as a whole.
    pub personal: Vec<String>,
}

fn known(id: &GUID) -> Option<String> {
    let mut p = std::ptr::null_mut();
    unsafe {
        let hr = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p);
        let s = (hr >= 0 && !p.is_null()).then(|| {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        });
        CoTaskMemFree(p as _);
        s
    }
}

impl Env {
    pub fn new(vars: &[(&str, &str)], personal: &[&str]) -> Env {
        let mut m: HashMap<String, Vec<String>> = HashMap::new();
        for (k, v) in vars {
            if let Some(v) = normalize(v) {
                let list = m.entry(k.to_lowercase()).or_default();
                if !list.contains(&v) {
                    list.push(v);
                }
            }
        }
        Env { vars: m, personal: personal.iter().filter_map(|p| normalize(p)).collect() }
    }

    /// `None` if Windows does not report a folder that the protection depends on.
    pub fn system() -> Option<Env> {
        let win = known(&FOLDERID_Windows)?;
        let profile = known(&FOLDERID_Profile)?;
        let docs = known(&FOLDERID_Documents)?;
        let local = known(&FOLDERID_LocalAppData)?;
        let drive = format!("{}\\", win.get(..2)?);
        let mut vars = vec![
            ("systemdrive", drive),
            ("windir", win.clone()),
            ("systemroot", win),
            ("userprofile", profile),
            ("documents", docs.clone()),
            ("temp", format!("{local}\\Temp")),
            ("localappdata", local),
            ("appdata", known(&FOLDERID_RoamingAppData)?),
            ("locallowappdata", known(&FOLDERID_LocalAppDataLow)?),
            ("programdata", known(&FOLDERID_ProgramData)?),
            ("public", known(&FOLDERID_Public)?),
            ("users", known(&FOLDERID_UserProfiles)?),
        ];
        for id in [&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX64, &FOLDERID_ProgramFilesX86] {
            vars.extend(known(id).map(|p| ("programfiles", p)));
        }
        for id in [&FOLDERID_ProgramFilesCommon, &FOLDERID_ProgramFilesCommonX86] {
            vars.extend(known(id).map(|p| ("commonprogramfiles", p)));
        }
        let mut personal = vec![docs];
        for id in [
            &FOLDERID_Desktop, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Music, &FOLDERID_Videos,
            &FOLDERID_SavedGames, &FOLDERID_Favorites, &FOLDERID_Contacts, &FOLDERID_Links, &FOLDERID_SkyDrive,
        ] {
            personal.extend(known(id));
        }
        for v in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
            personal.extend(std::env::var(v).ok());
        }
        let v: Vec<(&str, &str)> = vars.iter().map(|(a, b)| (*a, b.as_str())).collect();
        let p: Vec<&str> = personal.iter().map(String::as_str).collect();
        Some(Env::new(&v, &p))
    }

    pub fn var(&self, name: &str) -> &[String] {
        self.vars.get(name).map_or(&[], Vec::as_slice)
    }

    /// Expands a leading `%Var%` and normalizes, keeping wildcards.
    /// `None` for an unknown variable or a path that is not absolute.
    pub fn expand(&self, pattern: &str) -> Option<Vec<String>> {
        let Some(rest) = pattern.strip_prefix('%') else {
            return normalize(pattern).map(|p| vec![p]);
        };
        let (var, tail) = rest.split_once('%')?;
        if tail.contains('%') || !(tail.is_empty() || tail.starts_with('\\')) {
            return None;
        }
        let bases = self.vars.get(&var.to_lowercase())?;
        bases.iter().map(|b| normalize(&format!("{b}\\{tail}"))).collect()
    }
}
