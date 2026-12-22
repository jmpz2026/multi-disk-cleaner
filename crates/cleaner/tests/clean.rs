//! Every test deletes only inside a temporary folder that it creates, and removes from the
//! Recycle Bin only the entries that it put there.

use mdc_cleaner::{bin, command, plan::Outcome, prepare, run, Log, Reason, Selection};
use mdc_rules::{classify, rule, Env, Hit, RuleSet};
use mdc_scanner::{tree::Tree, walk, Progress};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        // Rules use long names, and TEMP can be a short one such as `C:\Users\RUNNER~1`.
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let temp = temp.to_str().unwrap().trim_start_matches(r"\\?\");
        let d = Path::new(temp).join(format!("mdc-clean-{}-{n}", std::process::id()));
        fs::create_dir(&d).unwrap();
        Dir(d)
    }

    fn file(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
        p
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(format!(r"\\?\{}", self.0.display()));
    }
}

struct Scanned {
    set: RuleSet,
    tree: Tree,
    hits: Vec<Hit>,
}

/// Scans the folder with one rule for `<dir>\junk*`.
fn scanned(d: &Dir, verdict: &str) -> Scanned {
    let text = format!(
        "[[rule]]\nid='junk'\nverdict='{verdict}'\npaths=['{}\\junk*']\ncommand='npm-cache-clean'\n\
         title={{es='a',en='a'}}\neffect={{es='a',en='a'}}\nregen={{es='a',en='a'}}",
        d.0.display()
    );
    let set = RuleSet::new(&Env::system().unwrap(), rule::parse(&text).unwrap(), Default::default()).unwrap();
    let tree = walk::scan(&d.0, &Progress::default()).unwrap().tree;
    let hits = classify(&set, &tree, u64::MAX, &|_| None);
    Scanned { set, tree, hits }
}

impl Scanned {
    fn plan(&self, acknowledged: bool) -> mdc_cleaner::Plan {
        let all: Vec<_> = self.hits.iter().map(|h| Selection { node: h.node, acknowledged }).collect();
        prepare(&self.set, &self.tree, &self.hits, &all)
    }

    /// Recycles the only hit.
    fn clean(&self, d: &Dir) -> Outcome {
        let plan = self.plan(true);
        assert_eq!((plan.items().len(), plan.refused().len()), (1, 0));
        let mut log = Log::open(&d.0.join("log.jsonl")).unwrap();
        let mut out = Vec::new();
        run(plan.confirm(), self.set.guard(), &self.tree, &mut log, &AtomicBool::new(false), &mut |r| out.push(r.outcome.clone()))
            .unwrap();
        assert_eq!(out.len(), 1);
        out.remove(0)
    }
}

/// Removes one entry of this test from the bin: `$Rxxx` and its record `$Ixxx`.
fn forget(bin_path: &str) {
    let r = Path::new(bin_path);
    let name = r.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("$R") && bin_path.to_lowercase().contains(r"\$recycle.bin\"), "{bin_path}");
    let _ = fs::remove_file(r.with_file_name(name.replacen("$R", "$I", 1)));
    let long = format!(r"\\?\{bin_path}");
    let _ = if r.is_dir() { fs::remove_dir_all(long) } else { fs::remove_file(long) };
}

fn junction(link: &Path, target: &Path) {
    let s = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).output().unwrap();
    assert!(s.status.success());
}

#[test]
fn recycles_a_folder_and_windows_restores_it() {
    let d = Dir::new();
    let f = d.file(r"junk\sub\a ñ.txt", "hello");
    d.file("keep.txt", "keep");
    let o = scanned(&d, "safe").clean(&d);
    let Outcome::Recycled { bin_path } = o else { panic!("{o:?}") };
    assert!(!d.0.join("junk").exists() && d.0.join("keep.txt").exists());
    assert!(Path::new(&bin_path).join(r"sub\a ñ.txt").exists());

    let script = "$b=(New-Object -ComObject Shell.Application).Namespace(10);\
        $b.Items() | Where-Object { $_.Path -eq $env:MDC_ITEM } | ForEach-Object { $_.InvokeVerb('undelete') }";
    let ps = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("MDC_ITEM", &bin_path)
        .status()
        .unwrap();
    let text = fs::read_to_string(&f);
    if text.is_err() {
        forget(&bin_path);
    }
    assert!(ps.success());
    assert_eq!(text.unwrap(), "hello");

    let log = fs::read_to_string(d.0.join("log.jsonl")).unwrap();
    let lines: Vec<serde_json::Value> = log.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 2);
    assert_eq!((&lines[0]["event"], &lines[0]["action"], &lines[0]["files"]), (&"start".into(), &"recycle".into(), &1.into()));
    assert_eq!(lines[1]["outcome"]["recycled"]["bin_path"], bin_path.as_str());
}

#[test]
fn recycles_a_single_file() {
    let d = Dir::new();
    let f = d.file("junk.log", "x");
    let o = scanned(&d, "safe").clean(&d);
    let Outcome::Recycled { bin_path } = o else { panic!("{o:?}") };
    assert!(!f.exists());
    forget(&bin_path);
}

#[test]
fn skips_what_changed_after_the_scan() {
    type Change = fn(&Dir);
    let changes: [Change; 5] = [
        |d| fs::write(d.0.join(r"junk\a.txt"), "longer than before").unwrap(),
        |d| {
            // Same size, other date.
            fs::File::options().write(true).open(d.0.join(r"junk\a.txt")).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap()
        },
        |d| {
            d.file(r"junk\sub\new.txt", "");
        },
        |d| fs::remove_file(d.0.join(r"junk\sub\b.txt")).unwrap(),
        |d| {
            fs::remove_file(d.0.join(r"junk\a.txt")).unwrap();
            fs::create_dir(d.0.join(r"junk\a.txt")).unwrap();
        },
    ];
    for (i, change) in changes.iter().enumerate() {
        let d = Dir::new();
        d.file(r"junk\a.txt", "a");
        d.file(r"junk\sub\b.txt", "b");
        let s = scanned(&d, "safe");
        change(&d);
        let o = s.clean(&d);
        assert!(matches!(o, Outcome::Skipped(Reason::Changed(_))), "{i}: {o:?}");
        assert!(d.0.join("junk").exists());
    }
}

#[test]
fn skips_a_folder_swapped_for_a_junction() {
    let d = Dir::new();
    d.file(r"junk\a.txt", "a");
    let precious = d.file(r"other\a.txt", "a");
    let s = scanned(&d, "safe");
    fs::rename(d.0.join("junk"), d.0.join("moved")).unwrap();
    junction(&d.0.join("junk"), &d.0.join("other"));
    assert_eq!(s.clean(&d), Outcome::Skipped(Reason::Link));
    assert!(precious.exists());
}

#[test]
fn skips_when_a_parent_became_a_junction() {
    let d = Dir::new();
    d.file(r"junk\a.txt", "a");
    let s = scanned(&d, "safe");
    let real = Dir(d.0.with_extension("real"));
    fs::rename(&d.0, &real.0).unwrap();
    junction(&d.0, &real.0);
    let o = s.clean(&d);
    assert_eq!(o, Outcome::Skipped(Reason::Redirected));
    assert!(real.0.join(r"junk\a.txt").exists());
    fs::remove_dir(&d.0).unwrap(); // only the junction
}

#[test]
fn a_junction_inside_is_not_followed() {
    let d = Dir::new();
    d.file(r"junk\a.txt", "a");
    let precious = d.file(r"other\b.txt", "b");
    junction(&d.0.join(r"junk\link"), &d.0.join("other"));
    let o = scanned(&d, "safe").clean(&d);
    assert!(precious.exists());
    let Outcome::Recycled { bin_path } = o else { panic!("{o:?}") };
    fs::remove_dir(Path::new(&bin_path).join("link")).unwrap();
    forget(&bin_path);
    assert!(precious.exists());
}

#[test]
fn a_file_in_use_stays_whole() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = Dir::new();
    d.file(r"junk\a.txt", "a");
    let busy = d.file(r"junk\sub\busy.txt", "b");
    let s = scanned(&d, "safe");
    let open = fs::OpenOptions::new().read(true).share_mode(1).open(&busy).unwrap();
    let o = s.clean(&d);
    drop(open);
    assert!(matches!(o, Outcome::Failed(_)), "{o:?}");
    assert!(busy.exists() && d.0.join(r"junk\a.txt").exists());
}

#[test]
fn long_paths_and_names_windows_misreads() {
    let d = Dir::new();
    let long = format!(r"\\?\{}\junk\{}\{}", d.0.display(), "x".repeat(150), "y".repeat(150));
    fs::create_dir_all(&long).unwrap();
    fs::write(format!(r"{long}\a.txt"), "a").unwrap();
    let o = scanned(&d, "safe").clean(&d);
    let Outcome::Recycled { bin_path } = o else { panic!("{o:?}") };
    let inside = format!(r"\\?\{bin_path}\{}\{}\a.txt", "x".repeat(150), "y".repeat(150));
    assert!(Path::new(&inside).exists());
    forget(&bin_path);

    let d = Dir::new();
    let long = format!(r"\\?\{}\junk{}", d.0.display(), "x".repeat(230));
    fs::create_dir(&long).unwrap();
    let o = scanned(&d, "safe").clean(&d);
    assert!(matches!(o, Outcome::Skipped(Reason::TooLong(_))), "{o:?}");

    let d = Dir::new();
    let twin = d.file("junk", "neighbour");
    fs::write(format!(r"\\?\{}\junk.", d.0.display()), "dot").unwrap();
    let s = scanned(&d, "safe");
    let dotted = s.hits.iter().find(|h| s.tree.name(h.node) == "junk.").unwrap();
    let plan = prepare(&s.set, &s.tree, &s.hits, &[Selection { node: dotted.node, acknowledged: true }]);
    let mut log = Log::open(&d.0.join("log.jsonl")).unwrap();
    let mut out = None;
    run(plan.confirm(), s.set.guard(), &s.tree, &mut log, &AtomicBool::new(false), &mut |r| out = Some(r.outcome.clone())).unwrap();
    assert_eq!(out, Some(Outcome::Skipped(Reason::UnsafeName)));
    assert!(twin.exists());
}

#[test]
fn skips_what_does_not_fit_in_the_bin() {
    let d = Dir::new();
    let f = d.file("junk.bin", "");
    // Sparse, so it takes no real space.
    assert!(std::process::Command::new("fsutil").args(["sparse", "setflag"]).arg(&f).output().unwrap().status.success());
    let room = bin::query(&bin::volume(f.to_str().unwrap()).unwrap()).unwrap();
    fs::File::options().write(true).open(&f).unwrap().set_len(room.capacity + (1 << 20)).unwrap();
    assert_eq!(scanned(&d, "safe").clean(&d), Outcome::Skipped(Reason::BinFull));
    assert!(f.exists());
}

#[test]
fn hard_links_count_in_full_for_the_bin() {
    let d = Dir::new();
    let f = d.file(r"junk\a.bin", "");
    assert!(std::process::Command::new("fsutil").args(["sparse", "setflag"]).arg(&f).output().unwrap().status.success());
    let room = bin::query(&bin::volume(f.to_str().unwrap()).unwrap()).unwrap();
    // One name fits, two do not.
    fs::File::options().write(true).open(&f).unwrap().set_len((room.capacity - room.used) / 5 * 3).unwrap();
    fs::hard_link(&f, d.0.join(r"junk\b.bin")).unwrap();
    assert_eq!(scanned(&d, "safe").clean(&d), Outcome::Skipped(Reason::BinFull));
    assert!(f.exists());
}

#[test]
fn the_plan_only_takes_what_was_offered_and_accepted() {
    let d = Dir::new();
    d.file(r"junk\a.txt", "a");
    let s = scanned(&d, "review");
    assert_eq!(s.plan(false).refused()[0].1, Reason::NeedsAcknowledgement);
    assert_eq!(s.plan(true).items().len(), 1);
    // The scanned folder itself is not a result of any rule.
    let p = prepare(&s.set, &s.tree, &s.hits, &[Selection { node: 0, acknowledged: true }]);
    assert_eq!((p.items().len(), &p.refused()[0].1), (0, &Reason::NotOffered));
    let p = scanned(&d, "keep").plan(true);
    assert_eq!((p.items().len(), &p.refused()[0].1), (0, &Reason::NotOffered));
}

/// Recycles `gone.bin`, whose copies are the other names. `before` runs between the plan and the cleanup.
fn clean_copy(d: &Dir, others: &[&str], before: impl FnOnce()) -> Outcome {
    let s = scanned(d, "safe");
    let at = |name: &str| s.tree.child(0, name).unwrap();
    let mut plan = prepare(&s.set, &s.tree, &s.hits, &[]);
    let chosen = Selection { node: at("gone.bin"), acknowledged: true };
    plan.add_duplicates(&s.set, &s.tree, &[(chosen, others.iter().map(|n| at(n)).collect())]);
    assert_eq!(plan.items().len(), 1, "{:?}", plan.refused());
    before();
    let mut log = Log::open(&d.0.join("log.jsonl")).unwrap();
    let mut out = Vec::new();
    run(plan.confirm(), s.set.guard(), &s.tree, &mut log, &AtomicBool::new(false), &mut |r| out.push(r.outcome.clone())).unwrap();
    out.remove(0)
}

#[test]
fn a_duplicate_moves_only_while_an_identical_copy_stays() {
    let d = Dir::new();
    let (gone, one, two) = (d.file("gone.bin", "same"), d.file("one.bin", "same"), d.file("two.bin", "same"));
    let skipped = Outcome::Skipped(Reason::NoCopyLeft);
    // Same size and date, other content: only reading it shows the difference.
    let swap = |p: &Path, text: &str| {
        let time = fs::metadata(p).unwrap().modified().unwrap();
        fs::write(p, text).unwrap();
        fs::OpenOptions::new().write(true).open(p).unwrap().set_modified(time).unwrap();
    };
    assert_eq!(clean_copy(&d, &["one.bin"], || swap(&one, "diff")), skipped);
    assert_eq!(clean_copy(&d, &["two.bin"], || fs::remove_file(&two).unwrap()), skipped);
    // A program that is writing to the copy may change it at any moment.
    swap(&one, "same");
    let writer = fs::OpenOptions::new().append(true).open(&one).unwrap();
    assert_eq!(clean_copy(&d, &["one.bin"], || ()), skipped);
    drop(writer);
    assert!(gone.exists());

    // One bad copy does not matter if another one is good.
    d.file("two.bin", "diff");
    let o = clean_copy(&d, &["two.bin", "one.bin"], || ());
    let Outcome::Recycled { bin_path } = o else { panic!("{o:?}") };
    forget(&bin_path);
    assert!(!gone.exists());
    assert_eq!(fs::read_to_string(one).unwrap(), "same");
}

#[test]
fn a_copy_that_is_also_leaving_does_not_count() {
    let d = Dir::new();
    for p in ["a.bin", "b.bin", r"junk\c.bin", r"junk\d.bin"] {
        d.file(p, "same");
    }
    let s = scanned(&d, "safe");
    let junk = s.tree.child(0, "junk").unwrap();
    let (a, b) = (s.tree.child(0, "a.bin").unwrap(), s.tree.child(0, "b.bin").unwrap());
    let (c, e) = (s.tree.child(junk, "c.bin").unwrap(), s.tree.child(junk, "d.bin").unwrap());
    let pick = |node, acknowledged| Selection { node, acknowledged };
    let plan = |folder: &[Selection], chosen: &[(Selection, Vec<u32>)]| {
        let mut p = prepare(&s.set, &s.tree, &s.hits, folder);
        let before = p.items().len();
        p.add_duplicates(&s.set, &s.tree, chosen);
        let why: Vec<Reason> = p.refused().iter().map(|r| r.1.clone()).collect();
        (p.items().len() - before, why)
    };
    let folder = [pick(junk, true)];
    assert_eq!(plan(&[], &[(pick(a, true), vec![b])]), (1, vec![]));
    assert_eq!(plan(&[], &[(pick(a, false), vec![b])]), (0, vec![Reason::NeedsAcknowledgement]));
    // Every copy chosen, even if the caller says the others stay.
    assert_eq!(plan(&[], &[(pick(a, true), vec![b]), (pick(b, true), vec![a])]), (0, vec![Reason::NoCopyLeft; 2]));
    // The only other copy leaves with its folder.
    assert_eq!(plan(&folder, &[(pick(a, true), vec![c])]), (0, vec![Reason::NoCopyLeft]));
    assert_eq!(plan(&folder, &[(pick(c, true), vec![a, e])]), (0, vec![Reason::InsideAnother]));
}

#[test]
fn cancelling_or_a_broken_log_deletes_nothing() {
    let d = Dir::new();
    let f = d.file(r"junk\a.txt", "a");
    let s = scanned(&d, "safe");
    let path = d.0.join("log.jsonl");
    let mut log = Log::open(&path).unwrap();
    let mut out = Vec::new();
    run(s.plan(true).confirm(), s.set.guard(), &s.tree, &mut log, &AtomicBool::new(true), &mut |r| out.push(r.outcome.clone())).unwrap();
    assert_eq!(out, [Outcome::Skipped(Reason::Cancelled)]);

    // A lock held by another handle makes the write fail.
    let lock = fs::File::options().read(true).write(true).open(&path).unwrap();
    lock.lock().unwrap();
    let r = run(s.plan(true).confirm(), s.set.guard(), &s.tree, &mut log, &AtomicBool::new(false), &mut |_| panic!("acted"));
    assert!(r.is_err());
    assert!(f.exists());
}

#[test]
fn runs_the_fixed_command_from_an_absolute_path() {
    let d = Dir::new();
    d.file(r"bin\npm.cmd", "@echo off\r\necho got %*\r\necho %*> \"%~dp0args.txt\"\r\nexit /b 3\r\n");
    d.file(r"bin\npm", "not a Windows program");
    let s = scanned(&d, "safe");
    let mut plan = prepare(&s.set, &s.tree, &s.hits, &[]);
    assert!(!plan.add_command(&s.set, "junk", ".;bin".as_ref()), "relative folders are ignored");
    assert!(!plan.add_command(&s.set, "other", d.0.join("bin").as_os_str()));
    assert!(plan.add_command(&s.set, "junk", d.0.join("bin").as_os_str()));
    let mut log = Log::open(&d.0.join("log.jsonl")).unwrap();
    let mut out = None;
    run(plan.confirm(), s.set.guard(), &s.tree, &mut log, &AtomicBool::new(false), &mut |r| out = Some(r.outcome.clone())).unwrap();
    let Some(Outcome::CommandDone { code, output, .. }) = out else { panic!("{out:?}") };
    assert_eq!((code, output.as_str()), (Some(3), "got cache clean --force"));
    assert_eq!(fs::read_to_string(d.0.join(r"bin\args.txt")).unwrap().trim(), "cache clean --force");
}

#[test]
fn cancelling_a_command_ends_its_children() {
    let d = Dir::new();
    // The child keeps writing, so a survivor would be noticed.
    let p = d.file("slow.cmd", "@echo off\r\ncmd /c \"for /l %%i in (1,1,60) do @(echo x>> \"%~dp0beat.txt\" & ping -n 2 127.0.0.1 >nul)\"\r\n");
    let beat = d.0.join("beat.txt");
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    std::thread::scope(|s| {
        s.spawn(|| {
            while !beat.exists() && start.elapsed() < Duration::from_secs(15) {
                std::thread::sleep(Duration::from_millis(50));
            }
            cancel.store(true, Ordering::Relaxed);
        });
        assert_eq!(command::run(&p, &[], &cancel).unwrap().code, None);
    });
    assert!(start.elapsed() < Duration::from_secs(20));
    let size = fs::metadata(&beat).unwrap().len();
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(fs::metadata(&beat).unwrap().len(), size);
}
