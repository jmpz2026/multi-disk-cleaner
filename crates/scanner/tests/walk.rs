use mdc_scanner::{tree::flags, walk, Progress};
use std::{fs, path::PathBuf, process::Command};

/// A folder of our own under TEMP, removed at the end.
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("mdc-test-{name}-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Dir(p)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn counts_hard_links_once_and_does_not_follow_junctions() {
    let d = Dir::new("links");
    let outside = Dir::new("outside");
    fs::write(outside.0.join("big.bin"), vec![1u8; 500_000]).unwrap();
    fs::create_dir(d.0.join("sub")).unwrap();
    fs::write(d.0.join("sub").join("a.bin"), vec![1u8; 100_000]).unwrap();
    fs::hard_link(d.0.join("sub").join("a.bin"), d.0.join("b.bin")).unwrap();
    let ok = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(d.0.join("jump"))
        .arg(&outside.0)
        .output()
        .unwrap();
    assert!(ok.status.success());

    let s = walk::scan(&d.0, &Progress::default()).unwrap();
    let t = &s.tree;
    assert_eq!(t.entry(0).size, 100_000);
    assert!(t.entry(0).alloc >= 100_000 && t.entry(0).alloc < 200_000);
    let jump = t.child(0, "jump").unwrap();
    assert!(t.entry(jump).flags & flags::LINK != 0);
    assert!(t.children(jump).is_empty());
    let links = (0..t.len() as u32).filter(|&i| t.entry(i).flags & flags::HARDLINK != 0).count();
    assert_eq!(links, 1);
}

#[test]
fn handles_long_and_unicode_paths() {
    let d = Dir::new("long");
    let mut p = PathBuf::from(format!(r"\\?\{}", d.0.display()));
    for _ in 0..8 {
        p.push("carpeta-ñ-".repeat(6));
    }
    fs::create_dir_all(&p).unwrap();
    fs::write(p.join("fin.txt"), b"hola").unwrap();
    assert!(p.as_os_str().len() > 300);
    let s = walk::scan(&d.0, &Progress::default()).unwrap();
    assert!(s.unreadable.is_empty());
    assert_eq!(s.tree.files(0), 1);
    assert_eq!(s.tree.entry(0).size, 4);
}

#[test]
fn a_file_is_not_a_valid_root() {
    let d = Dir::new("root");
    let f = d.0.join("x.txt");
    fs::write(&f, b"x").unwrap();
    assert!(walk::scan(&f, &Progress::default()).is_err());
}
