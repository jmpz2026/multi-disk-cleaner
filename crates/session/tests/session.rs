//! Deletes only inside a temporary folder that each test creates. What goes to the Recycle Bin
//! is restored from there, so nothing of these tests stays in it.

use mdc_cleaner::{Outcome, Reason};
use mdc_rules::{rule, Env, RuleSet, Verdict};
use mdc_scanner::{walk, Progress};
use mdc_session::session::{Mark, PlanView};
use mdc_session::{Error, Session, Store};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        // Rules use long names, and TEMP can be a short one such as `C:\Users\RUNNER~1`.
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let temp = temp.to_str().unwrap().trim_start_matches(r"\\?\");
        let d = Path::new(temp).join(format!("mdc-session-{}-{n}", std::process::id()));
        fs::create_dir(&d).unwrap();
        let d = Dir(d);
        for (rel, size) in [("safe-a/x.bin", 90_000), ("safe-b/y.bin", 50_000), ("review/z.bin", 70_000), ("keep/k.bin", 30_000), ("plain/deep/p.mp4", 200_000)] {
            let p = d.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, vec![1u8; size]).unwrap();
        }
        d
    }

    fn session(&self) -> Session {
        let rule = |id: &str, verdict: &str, path: &str| {
            format!(
                "[[rule]]\nid='{id}'\nverdict='{verdict}'\npaths=['{}\\{path}']\ntitle={{es='t',en='t'}}\neffect={{es='e',en='e'}}\nregen={{es='r',en='r'}}\n",
                self.0.display()
            )
        };
        let text = rule("s", "safe", "safe-*") + &rule("r", "review", "review") + &rule("k", "keep", "keep") + &rule("n", "keep", "box\\in");
        let set = RuleSet::new(&Env::system().unwrap(), rule::parse(&text).unwrap(), Default::default()).unwrap();
        let scan = walk::scan(&self.0, &Progress::default()).unwrap();
        Session::new(set, scan, false, u64::MAX)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn id(s: &Session, path: &[&str]) -> u32 {
    path.iter().fold(0, |at, name| s.children(at, 0, 100).unwrap().rows.iter().find(|r| r.name == *name).unwrap().id)
}

fn prepare(s: &Session, ids: &[(u32, bool)]) -> PlanView {
    s.prepare(&ids.iter().map(|&(id, ack)| Mark { id, ack }).collect::<Vec<_>>(), &[]).unwrap()
}

#[test]
fn old_scan_numbers_are_rejected() {
    let d = Dir::new();
    let store = Store::default();
    assert_eq!(store.get(0).err(), Some(Error::StaleScan));
    let first = store.put(d.session()).scan();
    let second = store.put(d.session()).scan();
    assert_ne!(first, second);
    assert_eq!(store.get(first).err(), Some(Error::StaleScan));
    assert!(store.get(second).is_ok());
}

#[test]
fn pages_cover_every_child_once() {
    let d = Dir::new();
    let s = d.session();
    let all: Vec<u32> = s.children(0, 0, 100).unwrap().rows.iter().map(|r| r.id).collect();
    let mut paged = Vec::new();
    for at in (0..all.len() + 2).step_by(2) {
        let p = s.children(0, at, 2).unwrap();
        assert_eq!(p.total, all.len());
        paged.extend(p.rows.iter().map(|r| r.id));
    }
    assert_eq!((all.len(), &paged), (5, &all));
    assert_eq!(s.children(99_999, 0, 2).err(), Some(Error::NotFound));
}

#[test]
fn verdicts_reach_what_is_inside_and_totals_of_what_is_above() {
    let d = Dir::new();
    let s = d.session();
    let inside = s.detail(id(&s, &["safe-a", "x.bin"])).unwrap();
    assert_eq!(inside.row.verdict, Some(Verdict::Safe));
    assert_eq!(inside.steps.len(), 3);
    let root = s.detail(0).unwrap();
    assert_eq!(root.row.verdict, None);
    let of = |n| s.detail(id(&s, &[n])).unwrap().row.size;
    assert_eq!(root.mix.safe, of("safe-a") + of("safe-b"));
    assert_eq!((root.mix.review, root.mix.keep), (of("review"), of("keep")));
}

#[test]
fn treemap_opens_folders_but_not_items_with_a_verdict() {
    let d = Dir::new();
    let s = d.session();
    let cells = s.treemap(0, 900.0, 600.0).unwrap();
    let cell = |i| cells.iter().find(|c| c.id == Some(i));
    assert!(cell(id(&s, &["plain", "deep", "p.mp4"])).is_some());
    // A folder with only one folder inside shares its rectangle.
    assert_eq!(cell(id(&s, &["plain", "deep"])).unwrap().name, "plain\\deep");
    assert!(cell(id(&s, &["plain"])).is_none());
    assert!(cell(id(&s, &["safe-a"])).is_some_and(|c| !c.open));
    assert!(cell(id(&s, &["safe-a", "x.bin"])).is_none());
    assert!(cells.iter().all(|c| c.x >= 0 && c.y >= 0 && c.x + c.w <= 900 && c.y + c.h <= 600));

    // Too small to open: the folder must still say what is inside.
    fs::create_dir_all(d.0.join("box/in")).unwrap();
    fs::write(d.0.join("box/in/f.bin"), vec![1u8; 80_000]).unwrap();
    let boxed = d.session();
    let small = boxed.treemap(0, 40.0, 40.0).unwrap();
    let b = small.iter().find(|c| c.id == Some(id(&boxed, &["box"]))).unwrap();
    assert!(!b.open && b.verdict.is_none() && b.mix.keep >= 80_000);
    for bad in [f64::NAN, f64::INFINITY, -5.0, 0.0] {
        assert!(s.treemap(0, bad, 100.0).unwrap().is_empty());
    }
}

#[test]
fn only_safe_items_are_offered_as_a_group() {
    let d = Dir::new();
    let s = d.session();
    assert_eq!(s.safe_ids("s").len(), 2);
    assert!(s.safe_ids("r").is_empty() && s.safe_ids("k").is_empty());
    let order: Vec<Verdict> = s.groups().iter().map(|g| g.verdict).collect();
    assert_eq!(order, [Verdict::Safe, Verdict::Review, Verdict::Keep]);
    assert_eq!(s.items("s", Verdict::Safe, 1, 5).rows.len(), 1);
}

#[test]
fn preparing_refuses_what_was_not_offered_or_accepted() {
    let d = Dir::new();
    let s = d.session();
    let p = prepare(&s, &[(id(&s, &["review"]), false), (id(&s, &["keep"]), true), (id(&s, &["plain"]), true), (99_999, true)]);
    assert!(p.items.is_empty());
    let why: Vec<&Reason> = p.refused.iter().map(|r| &r.reason).collect();
    assert_eq!(why, [&Reason::NeedsAcknowledgement, &Reason::NotOffered, &Reason::NotOffered]);
    assert_eq!(s.prepare(&[], &["s".into()]).err(), Some(Error::NotFound));
    assert_eq!(s.prepare(&[], &["calc.exe".into()]).err(), Some(Error::NotFound));
}

#[test]
fn a_plan_runs_once_and_a_newer_one_replaces_it() {
    let d = Dir::new();
    let s = d.session();
    let log = d.0.join("log.jsonl");
    let cancel = AtomicBool::new(true); // cancelled: nothing is touched
    let old = prepare(&s, &[(id(&s, &["safe-a"]), false)]).token;
    let new = prepare(&s, &[(id(&s, &["safe-b"]), false)]).token;
    assert_eq!(s.clean(old, &log, &cancel, &mut |_| ()).err(), Some(Error::StalePlan));
    let r = s.clean(new, &log, &cancel, &mut |_| ()).unwrap();
    assert_eq!(r.done[0].outcome, Outcome::Skipped(Reason::Cancelled));
    assert_eq!(s.clean(new, &log, &cancel, &mut |_| ()).err(), Some(Error::StalePlan));
    assert!(d.0.join("safe-a").exists() && d.0.join("safe-b").exists());
    assert!(!s.summary().changed);
}

#[test]
fn cleaned_items_leave_the_view_and_can_be_restored() {
    let d = Dir::new();
    let s = d.session();
    let (a, before) = (id(&s, &["safe-a"]), s.detail(0).unwrap());
    let size = s.detail(a).unwrap().row.size;
    let p = prepare(&s, &[(a, false)]);
    let mut seen = 0;
    let r = s.clean(p.token, &d.0.join("log.jsonl"), &AtomicBool::new(false), &mut |_| seen += 1).unwrap();
    assert_eq!((r.done.len(), seen, r.error), (1, 1, None));
    let Outcome::Recycled { bin_path } = &r.done[0].outcome else { panic!("{:?}", r.done[0].outcome) };
    assert!(!d.0.join("safe-a").exists());

    assert_eq!(s.children(0, 0, 100).unwrap().total, 4);
    assert_eq!(s.detail(a).err(), Some(Error::NotFound));
    let after = s.detail(0).unwrap();
    assert_eq!((after.row.size, after.mix.safe), (before.row.size - size, before.mix.safe - size));
    assert_eq!(s.safe_ids("s").len(), 1);
    assert!(s.summary().changed);
    assert!(s.treemap(0, 900.0, 600.0).unwrap().iter().all(|c| c.id != Some(a)));

    fs::rename(bin_path, d.0.join("safe-a")).unwrap();
    assert_eq!(fs::metadata(d.0.join("safe-a/x.bin")).unwrap().len(), 90_000);
    let bin = PathBuf::from(bin_path);
    let record = bin.file_name().unwrap().to_string_lossy().replacen("$R", "$I", 1);
    fs::remove_file(bin.with_file_name(record)).unwrap();
}

fn said(risk: mdc_ai::Risk) -> mdc_ai::Advice {
    let t = String::from;
    mdc_ai::Advice { what: t("w"), program: t(""), risk, consequence: t("c"), confidence: mdc_ai::Confidence::Low }
}

#[test]
fn only_unknown_folders_are_described() {
    let d = Dir::new();
    for (p, n) in [("box/in/f.bin", 60_000), ("box/out/g.ISO", 80_000), ("games/a/1.pak", 70_000), ("games/b/2.pak", 65_000)] {
        fs::create_dir_all(d.0.join(p).parent().unwrap()).unwrap();
        fs::write(d.0.join(p), vec![1u8; n]).unwrap();
    }
    let s = d.session();
    let found = s.unknown(50_000);
    let names: Vec<String> = found.iter().map(|f| f.path.replace(&format!("{}\\", d.0.display()), "")).collect();
    // "box" holds a judged folder, and "games" is only a shelf: their content is described instead.
    assert_eq!(names, ["plain", "box\\out", "games\\a", "games\\b"]);
    assert_eq!((found[1].types[0].0.as_str(), &found[1].children[..], found[1].files), ("iso", &["g.ISO".to_string()][..], 1));
    assert!(found[1].newest.as_ref().is_some_and(|m| m.len() == 7));
    assert_eq!(s.unknown(150_000).len(), 1);
}

#[test]
fn an_ai_answer_offers_a_folder_but_never_beats_a_rule() {
    use mdc_ai::Risk;
    let d = Dir::new();
    fs::create_dir_all(d.0.join("box/in")).unwrap();
    fs::write(d.0.join("box/in/f.bin"), vec![1u8; 80_000]).unwrap();
    fs::create_dir(d.0.join("other")).unwrap();
    let s = d.session();
    let at = |p: &[&str]| id(&s, p);
    let (plain, keep, boxed, other) = (at(&["plain"]), at(&["keep"]), at(&["box"]), at(&["other"]));
    // Even an answer for something a rule covers changes nothing.
    s.advise(vec![(plain, said(Risk::Review)), (keep, said(Risk::Review)), (boxed, said(Risk::Review)), (other, said(Risk::Keep)), (at(&["keep", "k.bin"]), said(Risk::Review))]);
    let p = prepare(&s, &[(plain, true), (keep, true), (boxed, true), (other, true), (at(&["keep", "k.bin"]), true)]);
    assert_eq!(p.items.len(), 1);
    assert!(p.items[0].ai && p.items[0].verdict == Verdict::Review && p.items[0].effect.en == "c");
    assert_eq!(p.refused.len(), 4);
    assert!(p.refused.iter().all(|r| r.reason == Reason::NotOffered));
    assert_eq!(prepare(&s, &[(plain, false)]).refused[0].reason, Reason::NeedsAcknowledgement);
    // It is an explanation, not a verdict.
    let inside = s.detail(at(&["plain", "deep"])).unwrap();
    assert!(inside.row.verdict.is_none() && inside.advice.is_some());
    assert_eq!(s.summary().mix.review, s.detail(at(&["review"])).unwrap().row.size);
    assert_eq!(s.advised()[0].id, plain);
}

#[test]
fn duplicates_are_offered_until_one_copy_is_left() {
    let d = Dir::new();
    for p in ["copies/a.bin", "copies/b.bin", "plain/c.bin", "safe-a/d.bin"] {
        fs::create_dir_all(d.0.join(p).parent().unwrap()).unwrap();
        fs::write(d.0.join(p), vec![9u8; 40_000]).unwrap();
    }
    let s = d.session();
    let (a, b, c) = (id(&s, &["copies", "a.bin"]), id(&s, &["copies", "b.bin"]), id(&s, &["plain", "c.bin"]));
    assert!(s.duplicates(0, 10).is_none());
    // Nothing is a duplicate until the search says so.
    assert_eq!(prepare(&s, &[(a, true)]).refused[0].reason, Reason::NotOffered);
    s.find_duplicates(1000, &Default::default()).unwrap();

    let found = s.duplicates(0, 10).unwrap();
    let mut ids: Vec<u32> = found.rows[0].files.iter().map(|f| f.id).collect();
    ids.sort();
    let mut want = vec![a, b, c];
    want.sort();
    // The one in "safe-a" belongs to a rule.
    assert_eq!((found.total, ids), (1, want));
    let size = s.detail(a).unwrap().row.size;
    assert_eq!((found.freed, found.rows[0].freed), (2 * size, 2 * size));
    let age = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 - found.rows[0].files[0].modified;
    assert!((0..600).contains(&age), "{age}");

    let all = prepare(&s, &[(a, true), (b, true), (c, true)]);
    assert!(all.items.is_empty() && all.refused.iter().all(|r| r.reason == Reason::NoCopyLeft));
    assert_eq!(prepare(&s, &[(a, false)]).refused[0].reason, Reason::NeedsAcknowledgement);

    let p = prepare(&s, &[(a, true), (b, true)]);
    assert_eq!(p.items.len(), 2);
    assert!(p.items.iter().all(|i| i.verdict == Verdict::Review && i.copy.as_ref().is_some_and(|x| x.ends_with("c.bin"))));
    let r = s.clean(p.token, &d.0.join("log.jsonl"), &AtomicBool::new(false), &mut |_| ()).unwrap();
    for x in &r.done {
        let Outcome::Recycled { bin_path } = &x.outcome else { panic!("{:?}", x.outcome) };
        let bin = PathBuf::from(bin_path);
        let record = bin.file_name().unwrap().to_string_lossy().replacen("$R", "$I", 1);
        fs::remove_file(bin.with_file_name(record)).unwrap();
        fs::remove_file(bin).unwrap();
    }
    assert!(!d.0.join("copies/a.bin").exists() && d.0.join("plain/c.bin").exists());
    assert_eq!(s.duplicates(0, 10).unwrap().total, 0);
    assert_eq!(prepare(&s, &[(c, true)]).refused[0].reason, Reason::NoCopyLeft);
}

#[test]
fn names_travel_to_the_interface_as_agreed() {
    let j = |v| serde_json::to_string(&v).unwrap();
    assert_eq!(j(Error::StaleScan), r#"{"code":"stale-scan"}"#);
    assert_eq!(j(Error::Other("x".into())), r#"{"code":"other","detail":"x"}"#);
    assert_eq!(serde_json::to_string(&Verdict::Safe).unwrap(), r#""safe""#);
    assert_eq!(serde_json::to_string(&Outcome::Skipped(Reason::BinFull)).unwrap(), r#"{"skipped":"bin-full"}"#);
}

#[test]
fn changes_point_to_the_folder_that_caused_them() {
    const KIB: usize = 1024;
    let d = Dir::new();
    let put = |rel: &str, kib: usize| {
        let p = d.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![1u8; kib * KIB]).unwrap();
    };
    put("a/deep/er/grows.bin", 400);
    put("a/loose/x.bin", 200);
    put("same/x.bin", 300);
    put("old/inner/x.bin", 500);
    put("small/x.bin", 20);
    put("less/x.bin", 900);
    let (kept, least) = (100 * KIB as u64, 60 * KIB as u64);
    let past = d.session().large_folders(kept);
    assert_eq!(past[0].0, d.0.display().to_string());
    assert!(!past.iter().any(|(p, _)| p.ends_with("small")));

    let same = d.session().changes(&past, kept, least);
    assert!(same.rows.is_empty() && same.before == same.after);

    put("a/deep/er/grows.bin", 1400);
    put("new/inner/x.bin", 800);
    put("small/x.bin", 130); // Over the limit now, but its change can be tiny.
    put("less/x.bin", 40); // Under the limit now, but still there.
    fs::remove_dir_all(d.0.join("old")).unwrap();
    let s = d.session();
    let c = s.changes(&past.iter().map(|(p, n)| (p.to_uppercase(), *n)).collect::<Vec<_>>(), kept, least);
    let rows: Vec<_> = c.rows.iter().map(|r| (r.kind, r.path.to_lowercase())).collect();
    let at = |rel: &str| d.0.join(rel).display().to_string().to_lowercase();
    use mdc_session::changes::Kind::*;
    assert_eq!(rows, [(Grown, at("a\\deep\\er")), (Shrunk, at("less")), (New, at("new")), (Gone, at("old"))]);
    assert_eq!(s.detail(c.rows[0].id.unwrap()).unwrap().path.to_lowercase(), rows[0].1);
    assert_eq!((c.rows[2].before, c.rows[3].id, c.rows[3].after, c.hidden), (None, None, 0, 0));

    // Files directly inside a folder are its own change.
    put("a/loose.bin", 700);
    let c = d.session().changes(&s.large_folders(kept), kept, least);
    assert_eq!(c.rows.len(), 1);
    assert_eq!(c.rows[0].path, d.0.join("a").display().to_string());
}

#[test]
fn the_chat_only_proposes_what_the_app_offers() {
    use mdc_ai::{Lang, DETAIL, LARGEST, PROPOSE, SEARCH};
    use serde_json::json;
    let d = Dir::new();
    let s = d.session();
    let mut shown = Vec::new();
    let mut look = |name: &str, input: serde_json::Value| s.look(name, &input, Lang::Es, &mut shown);
    let (safe, keep, plain) = (id(&s, &["safe-a"]), id(&s, &["keep"]), id(&s, &["plain"]));
    let inside = id(&s, &["safe-a", "x.bin"]);

    let found = look(SEARCH, json!({"text": "P.MP"})).unwrap();
    assert_eq!((&found["total"], &found["items"][0]["verdict"]), (&json!(1), &json!(null)));
    let ids = |v: serde_json::Value| v["items"].as_array().unwrap().iter().map(|i| i["id"].as_u64().unwrap() as u32).collect::<Vec<_>>();
    assert_eq!(ids(look(LARGEST, json!({"kind": "cleanable"})).unwrap()), [safe, id(&s, &["review"]), id(&s, &["safe-b"])]);
    assert_eq!(ids(look(LARGEST, json!({"kind": "files", "folder": safe})).unwrap()), [inside]);
    // "plain" only holds "deep", which says more.
    let folders = ids(look(LARGEST, json!({"kind": "folders"})).unwrap());
    assert!(folders.contains(&id(&s, &["plain", "deep"])) && !folders.contains(&plain));
    let about = look(DETAIL, json!({"id": safe})).unwrap();
    assert_eq!((&about["verdict"], &about["why"]["if_deleted"], &about["items_inside"]), (&json!("safe"), &json!("e"), &json!(1)));

    for (name, bad) in [
        ("delete", json!({})), (SEARCH, json!({"text": "a"})), (SEARCH, json!(null)), (LARGEST, json!({"kind": "all"})), (DETAIL, json!({"id": 9_999_999})),
        (DETAIL, json!({"id": -1})), (LARGEST, json!({"kind": "files", "folder": 9_999_999})), (PROPOSE, json!({"ids": []})), (PROPOSE, json!({"ids": [safe], "run": true})),
    ] {
        assert!(look(name, bad.clone()).is_err(), "{name} {bad}");
    }
    let r = look(PROPOSE, json!({"ids": [safe, safe, keep, plain, inside, 0, 9_999_999]})).unwrap();
    assert_eq!(r["not_accepted"].as_array().unwrap().len(), 5);
    assert_eq!(shown.iter().map(|p| (p.id, p.verdict, p.rule.as_str())).collect::<Vec<_>>(), [(safe, Verdict::Safe, "s")]);

    // An unknown folder needs an earlier "review" answer.
    s.advise(vec![(plain, said(mdc_ai::Risk::Keep))]);
    s.look(PROPOSE, &json!({"ids": [plain]}), Lang::Es, &mut shown).unwrap();
    assert_eq!(shown.len(), 1);
    s.advise(vec![(plain, said(mdc_ai::Risk::Review))]);
    s.look(PROPOSE, &json!({"ids": [plain]}), Lang::Es, &mut shown).unwrap();
    assert_eq!((shown[1].id, shown[1].rule.as_str()), (plain, "ai"));
    assert_eq!(prepare(&s, &[(shown[0].id, true), (shown[1].id, true)]).items.len(), 2);
}
