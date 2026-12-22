//! Compact in-memory file tree. The UI never receives it whole: it asks for slices.

use std::io::{self, Read, Write};

pub const NONE: u32 = u32::MAX;

pub mod flags {
    pub const DIR: u8 = 1;
    /// Another name of a file already counted. Its `alloc` and `size` are 0.
    pub const HARDLINK: u8 = 2;
    /// Junction, symlink or mount point. Never followed.
    pub const LINK: u8 = 4;
    /// Content lives in the cloud (OneDrive and similar). Deleting it deletes the cloud copy.
    pub const CLOUD: u8 = 8;
    pub const SYSTEM: u8 = 16;
    /// The directory could not be listed, so its totals are incomplete.
    pub const UNREADABLE: u8 = 32;
}

/// One file or directory as reported by a scan backend.
#[derive(Clone, Copy, Debug, Default)]
pub struct Entry {
    pub parent: u32,
    pub size: u64,
    pub alloc: u64,
    /// Windows FILETIME (100 ns since 1601), 0 when unknown.
    pub mtime: u64,
    pub flags: u8,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    e: Entry,
    name_at: u32,
    name_len: u16,
    files: u32,
    kids_at: u32,
    kids_len: u32,
}

/// Collects entries in any order. Index 0 is always the root.
pub struct Builder {
    nodes: Vec<Node>,
    names: Vec<u8>,
}

impl Builder {
    pub fn new(root: &str) -> Self {
        let mut b = Builder { nodes: Vec::new(), names: Vec::new() };
        b.push(root, Entry { parent: NONE, flags: flags::DIR, ..Default::default() });
        b
    }

    pub fn push(&mut self, name: &str, e: Entry) -> u32 {
        let at = self.names.len();
        // NTFS names have at most 255 UTF-16 units, so only a hostile root could be longer.
        let len = name.len().min(u16::MAX as usize);
        assert!(at + len <= u32::MAX as usize && self.nodes.len() < NONE as usize, "tree too large");
        self.names.extend_from_slice(&name.as_bytes()[..len]);
        self.nodes.push(Node { e, name_at: at as u32, name_len: len as u16, files: 0, kids_at: 0, kids_len: 0 });
        (self.nodes.len() - 1) as u32
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn entry_mut(&mut self, i: u32) -> &mut Entry {
        &mut self.nodes[i as usize].e
    }

    /// Links children, adds up directory totals and sorts children by size on disk.
    #[allow(clippy::needless_range_loop)] // the loop writes to other items of the same list
    pub fn finish(mut self) -> Tree {
        let n = self.nodes.len();
        for i in 1..n {
            let p = self.nodes[i].e.parent as usize;
            if p < n && p != i {
                self.nodes[p].kids_len += 1;
            }
        }
        let mut at = 0u32;
        for node in &mut self.nodes {
            node.kids_at = at;
            at += node.kids_len;
        }
        let mut kids = vec![0u32; at as usize];
        let mut next: Vec<u32> = self.nodes.iter().map(|x| x.kids_at).collect();
        for i in 1..n {
            let p = self.nodes[i].e.parent as usize;
            if p < n && p != i {
                kids[next[p] as usize] = i as u32;
                next[p] += 1;
            }
        }
        drop(next);

        // Walking down from the root skips orphans and cycles. Each node has one parent,
        // so nothing reachable from the root is visited twice.
        let mut order = Vec::with_capacity(n);
        order.push(0u32);
        let mut i = 0;
        while i < order.len() {
            let x = &self.nodes[order[i] as usize];
            order.extend_from_slice(&kids[x.kids_at as usize..(x.kids_at + x.kids_len) as usize]);
            i += 1;
        }
        for &i in order.iter().rev() {
            let x = self.nodes[i as usize];
            let files = if x.e.flags & flags::DIR == 0 { 1 } else { x.files };
            self.nodes[i as usize].files = files;
            if i != 0 {
                let p = &mut self.nodes[x.e.parent as usize];
                p.e.size += x.e.size;
                p.e.alloc += x.e.alloc;
                p.files += files;
            }
        }
        for &i in &order {
            let x = self.nodes[i as usize];
            let range = x.kids_at as usize..(x.kids_at + x.kids_len) as usize;
            let nodes = &self.nodes;
            kids[range].sort_unstable_by_key(|&k| {
                let e = &nodes[k as usize].e;
                (std::cmp::Reverse(e.alloc), std::cmp::Reverse(e.size), k)
            });
        }
        let orphans = (n - order.len()) as u32;
        Tree { nodes: self.nodes, names: self.names, kids, orphans }
    }
}

pub struct Tree {
    nodes: Vec<Node>,
    names: Vec<u8>,
    kids: Vec<u32>,
    /// Entries whose parent chain does not reach the root.
    pub orphans: u32,
}

impl Tree {
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn name(&self, i: u32) -> &str {
        let x = &self.nodes[i as usize];
        std::str::from_utf8(&self.names[x.name_at as usize..][..x.name_len as usize]).unwrap_or("\u{fffd}")
    }

    /// For directories, `size` and `alloc` include everything below.
    pub fn entry(&self, i: u32) -> &Entry {
        &self.nodes[i as usize].e
    }

    pub fn files(&self, i: u32) -> u32 {
        self.nodes[i as usize].files
    }

    pub fn is_dir(&self, i: u32) -> bool {
        self.entry(i).flags & flags::DIR != 0
    }

    /// Children, largest on disk first.
    pub fn children(&self, i: u32) -> &[u32] {
        let x = &self.nodes[i as usize];
        &self.kids[x.kids_at as usize..(x.kids_at + x.kids_len) as usize]
    }

    pub fn path(&self, mut i: u32) -> String {
        let mut parts = Vec::new();
        while i != NONE && parts.len() < 4096 {
            parts.push(self.name(i));
            i = self.entry(i).parent;
        }
        let mut out = String::new();
        for p in parts.iter().rev() {
            if !out.is_empty() && !out.ends_with('\\') {
                out.push('\\');
            }
            out.push_str(p);
        }
        out
    }

    pub fn child(&self, dir: u32, name: &str) -> Option<u32> {
        let want = name.to_lowercase();
        self.children(dir).iter().copied().find(|&k| self.name(k).to_lowercase() == want)
    }
}

const MAGIC: &[u8; 8] = b"MDCTREE1";
const REC: usize = 4 + 8 + 8 + 8 + 1 + 2;

impl Builder {
    /// Wire format between the elevated helper and the app.
    pub fn write_to(&self, w: &mut impl Write) -> io::Result<()> {
        w.write_all(MAGIC)?;
        w.write_all(&(self.nodes.len() as u32).to_le_bytes())?;
        w.write_all(&(self.names.len() as u32).to_le_bytes())?;
        for x in &self.nodes {
            let mut r = [0u8; REC];
            r[0..4].copy_from_slice(&x.e.parent.to_le_bytes());
            r[4..12].copy_from_slice(&x.e.size.to_le_bytes());
            r[12..20].copy_from_slice(&x.e.alloc.to_le_bytes());
            r[20..28].copy_from_slice(&x.e.mtime.to_le_bytes());
            r[28] = x.e.flags;
            r[29..31].copy_from_slice(&x.name_len.to_le_bytes());
            w.write_all(&r)?;
        }
        w.write_all(&self.names)
    }

    pub fn read_from(r: &mut impl Read) -> io::Result<Self> {
        let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
        let mut head = [0u8; 16];
        r.read_exact(&mut head)?;
        if &head[..8] != MAGIC {
            return Err(bad("not a scan stream"));
        }
        let n = u32::from_le_bytes(head[8..12].try_into().unwrap()) as usize;
        let names_len = u32::from_le_bytes(head[12..16].try_into().unwrap()) as usize;
        if n == 0 {
            return Err(bad("empty scan"));
        }
        // The counts are not trusted, so memory grows with the data that really arrives.
        let mut nodes = Vec::with_capacity(n.min(1 << 20));
        let mut at = 0usize;
        let mut rec = [0u8; REC];
        for i in 0..n {
            r.read_exact(&mut rec)?;
            let name_len = u16::from_le_bytes(rec[29..31].try_into().unwrap());
            let e = Entry {
                parent: u32::from_le_bytes(rec[0..4].try_into().unwrap()),
                size: u64::from_le_bytes(rec[4..12].try_into().unwrap()),
                alloc: u64::from_le_bytes(rec[12..20].try_into().unwrap()),
                mtime: u64::from_le_bytes(rec[20..28].try_into().unwrap()),
                flags: rec[28],
            };
            if (i == 0) != (e.parent == NONE) || (i != 0 && e.parent as usize >= n) {
                return Err(bad("bad parent"));
            }
            nodes.push(Node { e, name_at: at as u32, name_len, files: 0, kids_at: 0, kids_len: 0 });
            at += name_len as usize;
            if at > names_len {
                return Err(bad("bad name length"));
            }
        }
        if at != names_len {
            return Err(bad("bad name table"));
        }
        let mut names = Vec::new();
        r.take(names_len as u64).read_to_end(&mut names)?;
        if names.len() != names_len {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(Builder { nodes, names })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(parent: u32, alloc: u64) -> Entry {
        Entry { parent, size: alloc, alloc, ..Default::default() }
    }

    fn dir(parent: u32) -> Entry {
        Entry { parent, flags: flags::DIR, ..Default::default() }
    }

    #[test]
    fn totals_and_order_do_not_depend_on_insertion_order() {
        let mut b = Builder::new("C:\\");
        b.push("deep.bin", file(3, 50)); // the parent arrives later
        b.push("small.txt", file(0, 5));
        b.push("Folder", dir(0));
        let t = b.finish();
        assert_eq!(t.entry(0).alloc, 55);
        assert_eq!(t.files(0), 2);
        assert_eq!(t.children(0), &[3, 2]);
        assert_eq!(t.path(1), "C:\\Folder\\deep.bin");
        assert_eq!(t.child(0, "folder"), Some(3));
    }

    #[test]
    fn cycles_and_orphans_are_left_out() {
        let mut b = Builder::new("C:\\");
        b.push("a", dir(2));
        b.push("b", dir(1));
        b.push("lost", file(99, 1000));
        let t = b.finish();
        assert_eq!(t.orphans, 3);
        assert_eq!(t.entry(0).alloc, 0);
    }

    #[test]
    fn wire_round_trip_and_rejects_corruption() {
        let mut b = Builder::new("C:\\");
        b.push("ñandú.txt", file(0, 7));
        let mut buf = Vec::new();
        b.write_to(&mut buf).unwrap();
        let t = Builder::read_from(&mut &buf[..]).unwrap().finish();
        assert_eq!(t.path(1), "C:\\ñandú.txt");

        assert!(Builder::read_from(&mut &buf[..buf.len() - 1]).is_err());
        let mut bad = buf.clone();
        bad[16 + REC..16 + REC + 4].copy_from_slice(&500u32.to_le_bytes());
        assert!(Builder::read_from(&mut &bad[..]).is_err());
    }
}
