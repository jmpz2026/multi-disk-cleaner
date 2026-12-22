//! Paths that no rule and no AI answer can override.

use crate::{env::Env, paths};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// The folder and everything inside.
    Tree,
    /// Only the folder itself. Things inside may match a rule.
    Folder,
}

/// First folder of any drive.
const ROOT_TREES: &[&str] = &[
    "windows", "windows.old", "program files", "program files (x86)", "windowsapps", "wpsystem", "recovery", "boot",
    "efi", "system volume information", "documents and settings", "msocache", "pagefile.sys", "hiberfil.sys",
    "swapfile.sys", "dumpstack.log.tmp", "bootmgr", "bootnxt",
];

/// Credentials and keys, plus data Windows needs to repair or uninstall programs.
const TREES: &[&str] = &[
    r"%UserProfile%\.ssh",
    r"%UserProfile%\.gnupg",
    r"%UserProfile%\.aws",
    r"%UserProfile%\.azure",
    r"%UserProfile%\.kube",
    r"%AppData%\gnupg",
    r"%AppData%\Microsoft\Credentials",
    r"%AppData%\Microsoft\Crypto",
    r"%AppData%\Microsoft\Protect",
    r"%AppData%\Microsoft\SystemCertificates",
    r"%AppData%\Microsoft\Vault",
    r"%LocalAppData%\Microsoft\Credentials",
    r"%LocalAppData%\Microsoft\Vault",
    // Our own action log.
    r"%LocalAppData%\MultiDiskCleaner",
    r"%ProgramData%\Microsoft\Crypto",
    r"%ProgramData%\Microsoft\Windows Defender",
    r"%ProgramData%\Package Cache",
    r"%ProgramData%\Microsoft\VisualStudio\Packages",
];

const FOLDERS: &[&str] = &["%Users%", "%UserProfile%", "%AppData%", "%LocalAppData%", "%LocalLowAppData%", "%ProgramData%", "%Public%", "%Temp%"];

pub struct Protected {
    listed: HashMap<String, Guard>,
    /// Folders that hold a listed path somewhere below.
    above: HashSet<String>,
    users: Vec<String>,
    /// Profiles that are not another person's.
    own: Vec<String>,
}

impl Protected {
    pub fn new(env: &Env) -> Self {
        let mut listed = HashMap::new();
        let folders = FOLDERS.iter().filter_map(|p| env.expand(p)).flatten().chain(env.personal.iter().cloned());
        for p in folders {
            listed.insert(p, Guard::Folder);
        }
        // Trees go last so they win over a folder with the same path.
        let trees = ["%WinDir%", "%ProgramFiles%", "%CommonProgramFiles%"];
        for p in TREES.iter().chain(&trees).filter_map(|p| env.expand(p)).flatten() {
            listed.insert(p, Guard::Tree);
        }
        let mut above = HashSet::new();
        for p in listed.keys() {
            let mut p = p.as_str();
            while let Some((up, _)) = p.rsplit_once('\\') {
                above.insert(up.to_string());
                p = up;
            }
        }
        let own = env.var("userprofile").iter().chain(env.var("public")).cloned().collect();
        Protected { listed, above, users: env.var("users").to_vec(), own }
    }

    /// Guard placed on exactly this normalized path. Does not look at its parents.
    pub fn at(&self, path: &str) -> Option<Guard> {
        let Some((up, name)) = path.rsplit_once('\\') else {
            return Some(Guard::Folder); // a drive root
        };
        if up.len() == 2 && (name.starts_with('$') || ROOT_TREES.contains(&name)) {
            return Some(Guard::Tree);
        }
        if let Some(g) = self.listed.get(path) {
            return Some(*g);
        }
        let other = self.users.iter().any(|u| u == up) && !self.own.iter().any(|o| o == path);
        other.then_some(Guard::Tree)
    }

    /// True if a listed path is somewhere below.
    pub fn is_above(&self, path: &str) -> bool {
        self.above.contains(path)
    }

    /// Full check of one path as text, for code that is about to act on it.
    /// Anything that cannot be understood counts as protected.
    pub fn blocks(&self, raw: &str) -> bool {
        let Some(p) = paths::resolve(raw) else { return true };
        if self.at(&p).is_some() || self.is_above(&p) {
            return true;
        }
        let mut up = p.as_str();
        while let Some((u, _)) = up.rsplit_once('\\') {
            if self.at(u) == Some(Guard::Tree) {
                return true;
            }
            up = u;
        }
        false
    }
}
