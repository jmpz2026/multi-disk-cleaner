//! Fake trees with the traps listed in the plan. Nothing here touches the disk.

use mdc_rules::{classify, rule, winapp2, Env, Protected, RuleSet, Verdict};
use mdc_scanner::tree::{flags, Builder, Entry, Tree};
use std::collections::HashMap;

const ME: &str = r"C:\Users\Ana";
const DAY: u64 = 24 * 3600 * 10_000_000;
const NOW: u64 = 1000 * DAY;

fn env() -> Env {
    Env::new(
        &[
            ("systemdrive", r"C:\"),
            ("windir", r"C:\Windows"),
            ("users", r"C:\Users"),
            ("userprofile", ME),
            ("public", r"C:\Users\Public"),
            ("documents", r"C:\Users\Ana\Documents"),
            ("localappdata", r"C:\Users\Ana\AppData\Local"),
            ("locallowappdata", r"C:\Users\Ana\AppData\LocalLow"),
            ("appdata", r"C:\Users\Ana\AppData\Roaming"),
            ("temp", r"C:\Users\Ana\AppData\Local\Temp"),
            ("programdata", r"C:\ProgramData"),
            ("programfiles", r"C:\Program Files"),
            ("programfiles", r"C:\Program Files (x86)"),
        ],
        &[r"C:\Users\Ana\Documents", r"C:\Users\Ana\Desktop", r"C:\Users\Ana\Downloads"],
    )
}

/// Builds a tree from file paths. `?` flags go after `|`: `C:\a\b|link`.
fn tree(root: &str, files: &[&str]) -> Tree {
    let mut b = Builder::new(root);
    let mut dirs: HashMap<String, u32> = HashMap::new();
    for f in files {
        let (path, mark) = f.split_once('|').unwrap_or((f, ""));
        let rel = path.strip_prefix(root).unwrap().trim_start_matches('\\');
        let parts: Vec<&str> = rel.split('\\').collect();
        let (mut at, mut full) = (0, String::new());
        for (i, p) in parts.iter().enumerate() {
            full = format!("{full}\\{p}");
            let last = i + 1 == parts.len();
            let mut e = Entry { parent: at, mtime: DAY, ..Default::default() };
            if last {
                (e.size, e.alloc) = (100, 100);
                match mark {
                    "link" => e.flags = flags::DIR | flags::LINK,
                    "cloud" => e.flags = flags::CLOUD,
                    "new" => e.mtime = NOW,
                    "denied" => e.flags = flags::DIR | flags::UNREADABLE,
                    _ => {}
                }
                b.push(p, e);
            } else {
                e.flags = flags::DIR;
                at = *dirs.entry(full.clone()).or_insert_with(|| b.push(p, e));
            }
        }
    }
    b.finish()
}

fn run_with(set: &RuleSet, t: &Tree, markers: &[(&str, &str)]) -> Vec<(String, Verdict, String)> {
    let m: HashMap<String, String> = markers.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let mut v: Vec<_> = classify(set, t, NOW, &|p| m.get(p).cloned())
        .iter()
        .map(|h| (t.path(h.node), h.verdict, set.rules[h.rule as usize].id.clone()))
        .collect();
    v.sort();
    v
}

fn run(files: &[&str]) -> Vec<(String, Verdict, String)> {
    let set = RuleSet::new(&env(), rule::builtin(), Default::default()).unwrap();
    run_with(&set, &tree(r"C:\", files), &[])
}

fn paths(v: &[(String, Verdict, String)]) -> Vec<(&str, Verdict)> {
    v.iter().map(|x| (x.0.as_str(), x.1)).collect()
}

#[test]
fn node_modules_needs_its_project() {
    let v = run(&[
        r"C:\dev\locked\package.json",
        r"C:\dev\locked\package-lock.json",
        r"C:\dev\locked\node_modules\a\node_modules\b\i.js",
        r"C:\dev\loose\package.json",
        r"C:\dev\loose\NODE_MODULES\a\i.js",
        r"C:\dev\orphan\node_modules\a\i.js",
    ]);
    let want = [(r"C:\dev\locked\node_modules", Verdict::Safe), (r"C:\dev\loose\NODE_MODULES", Verdict::Review)];
    assert_eq!(paths(&v), want);
}

#[test]
fn node_modules_of_installed_programs_are_left_alone() {
    let mut files = Vec::new();
    for d in [
        r"C:\Users\Ana\AppData\Local\Programs\App",
        r"C:\Users\Ana\.vscode\extensions\x",
        r"D:\Tools\App\resources\app",
        r"C:\Program Files\App",
        r"C:\ProgramData\App",
    ] {
        for f in ["package.json", "package-lock.json", r"node_modules\a\i.js"] {
            files.push(format!("{d}\\{f}"));
        }
    }
    let (c, d): (Vec<&str>, Vec<&str>) = files.iter().map(String::as_str).partition(|f| f.starts_with('C'));
    assert!(run(&c).is_empty());
    let set = RuleSet::new(&env(), rule::builtin(), Default::default()).unwrap();
    assert!(run_with(&set, &tree(r"D:\", &d), &[]).is_empty());
}

#[test]
fn a_project_inside_documents_matches_but_documents_does_not() {
    let v = run(&[
        r"C:\Users\Ana\Documents\web\package.json",
        r"C:\Users\Ana\Documents\web\yarn.lock",
        r"C:\Users\Ana\Documents\web\node_modules\a\i.js",
        r"C:\Users\Ana\Documents\letter.docx",
        r"C:\Users\Luis\web\package-lock.json",
        r"C:\Users\Luis\web\node_modules\a\i.js",
    ]);
    assert_eq!(paths(&v), [(r"C:\Users\Ana\Documents\web\node_modules", Verdict::Safe)]);
}

#[test]
fn manual_maven_jars_stay_and_the_rest_can_go() {
    let r = r"C:\Users\Ana\.m2\repository";
    let files: Vec<String> = [
        r"org\lib\1\lib-1.jar", r"org\lib\1\_remote.repositories",
        r"dbr\core\1\core-1.jar", r"dbr\core\1\_remote.repositories",
        r"dbr\api\2\api-2.jar",
        r"dbr\web\3\web-3.jar", r"dbr\web\3\_remote.repositories",
    ].iter().map(|f| format!("{r}\\{f}")).collect();
    let marks = [
        (format!(r"{r}\org\lib\1\_remote.repositories"), "lib-1.jar>central=\n"),
        (format!(r"{r}\dbr\core\1\_remote.repositories"), "core-1.jar>=\n"),
        (format!(r"{r}\dbr\web\3\_remote.repositories"), "web-3.jar>central=\n"),
    ];
    let marks: Vec<(&str, &str)> = marks.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let set = RuleSet::new(&env(), rule::builtin(), Default::default()).unwrap();
    let v = run_with(&set, &tree(r"C:\", &files), &marks);
    let want = [
        (format!(r"{r}\dbr\api"), Verdict::Keep),
        (format!(r"{r}\dbr\core"), Verdict::Keep),
        (format!(r"{r}\dbr\web"), Verdict::Review),
        (format!(r"{r}\org"), Verdict::Review),
    ];
    let got: Vec<(String, Verdict)> = v.iter().map(|x| {
        // Keep is reported on the version folder; compare by artifact.
        let p = if x.1 == Verdict::Keep { x.0.rsplit_once('\\').unwrap().0.to_string() } else { x.0.clone() };
        (p, x.1)
    }).collect();
    assert_eq!(got, want);

    // The same repository scanned on its own gives the same answer.
    let v2 = run_with(&set, &tree(r, &files), &marks);
    assert_eq!(v, v2);
}

#[test]
fn links_are_not_reported_and_cloud_or_unreadable_is_never_safe() {
    let v = run(&[
        r"C:\a\package-lock.json", r"C:\a\node_modules|link",
        r"C:\b\package-lock.json", r"C:\b\node_modules\x|cloud",
        r"C:\c\package-lock.json", r"C:\c\node_modules\x|denied",
    ]);
    assert_eq!(paths(&v), [(r"C:\b\node_modules", Verdict::Review), (r"C:\c\node_modules", Verdict::Review)]);
}

#[test]
fn recent_temporary_files_stay() {
    let t = r"C:\Users\Ana\AppData\Local\Temp";
    let f = [format!(r"{t}\old\a"), format!(r"{t}\mixed\a"), format!(r"{t}\mixed\b|new"), format!(r"{t}\c.tmp|new")];
    let v = run(&f.iter().map(String::as_str).collect::<Vec<_>>());
    // `mixed` is in use, so its old files stay too.
    assert_eq!(paths(&v), [(&*format!(r"{t}\old"), Verdict::Safe)]);
}

#[test]
fn protected_paths_in_disguise() {
    let p = Protected::new(&env());
    for x in [
        r"C:\", r"c:\WINDOWS", r"\\?\C:\Windows\System32", r"C:\Users\Ana\..\..\Windows\Temp", r"C:\Program Files\X\cache",
        r"C:\Users", ME, r"C:\Users\Ana\DOCUMENTS\", r"C:\Users\Ana\AppData", r"C:\Users\Ana\.ssh\id_rsa", r"C:\Users\Luis\x",
        r"D:\Windows\x", r"D:\$RECYCLE.BIN\x", r"C:\pagefile.sys", r"C:\bogus~1\x", r"\\server\share\x", "relative", "",
        r"C:\Windows.\x", r"C:\Users\Ana\file:stream", r"C:\ProgramData\Microsoft\VisualStudio\Packages\x",
    ] {
        assert!(p.blocks(x), "{x}");
    }
    for x in [r"C:\Users\Ana\Documents\web\node_modules", r"C:\dev\windows", r"D:\games", r"C:\Users\Ana\AppData\Local\npm-cache"] {
        assert!(!p.blocks(x), "{x}");
    }
}

struct Fake;
impl winapp2::Probe for Fake {
    fn registry(&self, key: &str) -> bool {
        key == r"HKCU\Software\Here"
    }
    fn exists(&self, path: &str) -> bool {
        path.ends_with("here")
    }
}

const INI: &str = r"
; comment
[Tool Cache *]
LangSecRef=3024
Detect=HKCU\Software\Here
FileKey1=%LocalAppData%\Tool\Cache|*|REMOVESELF
FileKey2=%LocalAppData%\Tool|*.log;*.old
FileKey3=%ProgramFiles%\Tool|*|RECURSE
RegKey1=HKCU\Software\Tool
ExcludeKey1=FILE|%LocalAppData%\Tool\Cache\sub\|keep.dat

[Absent *]
DetectFile=%AppData%\nothing
FileKey1=%AppData%\Absent|*

[Google Chrome Saved Usernames & Passwords *]
LangSecRef=3029
FileKey1=%LocalAppData%\Google\Chrome\User Data\*|Login Data*

[Google Chrome Shopping Insights *]
LangSecRef=3029
FileKey1=%LocalAppData%\Google\Chrome\User Data\*\commerce|*

[Greedy *]
FileKey1=%Documents%|*|RECURSE
FileKey2=%SystemDrive%|*|RECURSE
FileKey3=%UserProfile%\..\..\Windows|*|RECURSE

[Only Registry *]
RegKey1=HKCU\Software\X

[Odd *]
FileKey1=%Unknown%\X|*

[Odder *]
FileKey1=%AppData%\X|*|NEWFLAG

[Future *]
DetectOS=10.0|
FileKey1=%AppData%\X|*

[Wild *]
FileKey1=%UserProfile%\*|*|RECURSE
";

#[test]
fn winapp2_is_filtered_and_only_ever_review() {
    let (env, own) = (env(), rule::builtin());
    let imp = winapp2::import(INI, &env, &Protected::new(&env), &Fake, own.len());
    let s = &imp.stats;
    assert_eq!((s.entries, s.imported, s.not_installed, s.personal), (10, 2, 1, 2));
    assert_eq!((s.registry_only, s.protected, s.not_understood), (1, 1, 3));

    let set = RuleSet::new(&env, own, imp).unwrap();
    let l = r"C:\Users\Ana\AppData\Local\Tool";
    let files = [
        format!(r"{l}\a.log"), format!(r"{l}\settings.json"), format!(r"{l}\deep\b.log"),
        format!(r"{l}\Cache\x\1"), format!(r"{l}\Cache\sub\keep.dat"), format!(r"{l}\Cache\sub\other.dat"),
        r"C:\Users\Ana\Documents\letter.docx".into(),
        r"C:\Users\Ana\AppData\Roaming\y".into(),
    ];
    let v = run_with(&set, &tree(r"C:\", &files.iter().map(String::as_str).collect::<Vec<_>>()), &[]);
    let want = [
        (format!(r"{l}\Cache\sub\other.dat"), Verdict::Review),
        (format!(r"{l}\Cache\x"), Verdict::Review),
        (format!(r"{l}\a.log"), Verdict::Review),
    ];
    assert_eq!(v.iter().map(|x| (x.0.clone(), x.1)).collect::<Vec<_>>(), want);
}

#[test]
fn an_own_rule_beats_winapp2() {
    let (env, own) = (env(), rule::builtin());
    let ini = "[Npm *]\nFileKey1=%LocalAppData%\\npm-cache\\_cacache|*|REMOVESELF\n";
    let imp = winapp2::import(ini, &env, &Protected::new(&env), &Fake, own.len());
    assert_eq!(imp.stats.imported, 1);
    let set = RuleSet::new(&env, own, imp).unwrap();
    let v = run_with(&set, &tree(r"C:\", &[r"C:\Users\Ana\AppData\Local\npm-cache\_cacache\x"]), &[]);
    assert_eq!((v[0].1, v[0].2.as_str()), (Verdict::Safe, "npm-cache"));
}

#[test]
fn wide_masks_do_not_reach_personal_files() {
    let (env, own) = (env(), rule::builtin());
    let ini = "[Google Chrome Caches *]\nLangSecRef=3029\nFileKey1=%LocalAppData%\\Google\\Chrome\\User Data\\*|*-journal|RECURSE\n";
    let imp = winapp2::import(ini, &env, &Protected::new(&env), &Fake, own.len());
    assert_eq!(imp.stats.imported, 1);
    let set = RuleSet::new(&env, own, imp).unwrap();
    let d = r"C:\Users\Ana\AppData\Local\Google\Chrome\User Data\Default";
    let f = [format!(r"{d}\Login Data-journal"), format!(r"{d}\Cookies-journal"), format!(r"{d}\Other-journal"), format!(r"{d}\File System\1\x-journal")];
    let v = run_with(&set, &tree(r"C:\", &f.iter().map(String::as_str).collect::<Vec<_>>()), &[]);
    assert_eq!(paths(&v), [(f[2].as_str(), Verdict::Review)]);
}

#[test]
fn very_deep_trees_do_not_crash() {
    let deep = format!(r"C:\{}x", "d\\".repeat(3000));
    assert!(run(&[&deep]).is_empty());
}
