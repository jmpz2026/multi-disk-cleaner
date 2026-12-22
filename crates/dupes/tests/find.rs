use mdc_dupes::{find, Cancelled, Found, Progress};
use mdc_scanner::{tree::Tree, walk};
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const SIZE: usize = 300_000;

struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("mdc-dupes-{}-{n}", std::process::id()));
        fs::create_dir(&d).unwrap();
        Dir(d)
    }

    fn file(&self, rel: &str, data: &[u8]) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, data).unwrap();
        p
    }

    fn tree(&self) -> Tree {
        walk::scan(&self.0, &Default::default()).unwrap().tree
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn names(t: &Tree, f: &Found) -> Vec<Vec<String>> {
    let mut all: Vec<Vec<String>> = f
        .groups
        .iter()
        .map(|g| {
            let mut v: Vec<String> = g.nodes.iter().map(|&n| t.name(n).to_string()).collect();
            v.sort();
            v
        })
        .collect();
    all.sort();
    all
}

fn all(t: &Tree) -> Found {
    find(t, 1000, &|_| false, &|_| false, &Progress::default()).unwrap()
}

#[test]
fn only_the_same_whole_content_is_a_duplicate() {
    let d = Dir::new();
    let data = vec![7u8; SIZE];
    d.file("a/one.bin", &data);
    d.file("b/two.bin", &data);
    d.file("c/three.bin", &data);
    // Same size, same start and same end.
    let mut middle = data.clone();
    middle[SIZE / 2] = 8;
    d.file("middle.bin", &middle);
    let mut end = data.clone();
    end[SIZE - 1] = 8;
    d.file("end.bin", &end);
    d.file("small-1.bin", &[1; 999]);
    d.file("small-2.bin", &[1; 999]);
    let t = d.tree();
    let p = Progress::default();
    let f = find(&t, 1000, &|_| false, &|_| false, &p).unwrap();
    assert_eq!(names(&t, &f), [["one.bin", "three.bin", "two.bin"]]);
    assert_eq!(f.unread, 0);
    assert_eq!(p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed));
}

#[test]
fn names_of_one_file_are_not_copies() {
    let d = Dir::new();
    let a = d.file("a.bin", &[7; SIZE]);
    fs::hard_link(&a, d.0.join("same.bin")).unwrap();
    assert!(all(&d.tree()).groups.is_empty());
    // Removing one of the names would free nothing, so it is not offered next to a real copy either.
    d.file("b.bin", &[7; SIZE]);
    d.file("c.bin", &[7; SIZE]);
    let t = d.tree();
    assert_eq!(names(&t, &all(&t)), [["b.bin", "c.bin"]]);
}

#[test]
fn skipped_folders_and_blocked_paths_are_left_out() {
    let d = Dir::new();
    for p in ["node_modules/x/a.bin", "secret/b.bin", "c.bin", "d.bin"] {
        d.file(p, &[7; SIZE]);
    }
    let t = d.tree();
    let skip = t.child(0, "node_modules").unwrap();
    let f = find(&t, 1000, &|i| i == skip, &|p| p.contains("secret"), &Progress::default()).unwrap();
    assert_eq!(names(&t, &f), [["c.bin", "d.bin"]]);
}

#[test]
fn files_that_changed_or_are_in_use_are_counted_not_trusted() {
    let d = Dir::new();
    for p in ["a.bin", "b.bin", "changed.bin", "busy.bin"] {
        d.file(p, &[7; SIZE]);
    }
    let t = d.tree();
    d.file("changed.bin", &[7; SIZE + 1]);
    let _busy = fs::OpenOptions::new().read(true).share_mode(0).open(d.0.join("busy.bin")).unwrap();
    let f = all(&t);
    assert_eq!(names(&t, &f), [["a.bin", "b.bin"]]);
    assert_eq!(f.unread, 2);
}

#[test]
fn a_cancelled_search_gives_nothing() {
    let d = Dir::new();
    d.file("a.bin", &[7; SIZE]);
    d.file("b.bin", &[7; SIZE]);
    let p = Progress::default();
    p.cancel.store(true, Ordering::Relaxed);
    assert!(matches!(find(&d.tree(), 1000, &|_| false, &|_| false, &p), Err(Cancelled)));
}
