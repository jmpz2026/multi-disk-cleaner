//! Finds files with the same content. It only reads.

use blake3::{Hash, Hasher};
use mdc_scanner::tree::{flags, Tree};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::*;

/// Smaller files free too little to be worth reading.
pub const LEAST: u64 = 1 << 20;
/// Read at each end before reading whole files.
const EDGE: u64 = 64 << 10;
const CHUNK: usize = 1 << 20;
/// Many short reads wait mostly for the disk, so several at once help.
const EDGE_THREADS: usize = 8;
/// Whole files one at a time: a hard disk gets much slower when it jumps between them.
const READ_THREADS: usize = 1;

pub const SHARE_READ: u32 = FILE_SHARE_READ.0;
pub const SHARE_DELETE: u32 = FILE_SHARE_DELETE.0;
const SHARE_ALL: u32 = FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0;

const NOT_HERE: u32 = FILE_ATTRIBUTE_OFFLINE.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0;

#[derive(Default)]
pub struct Progress {
    /// Bytes of whole files already read.
    pub done: AtomicU64,
    /// 0 until the files that need a whole read are known.
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}

/// Two or more files with the same content.
#[derive(Debug, PartialEq, Eq)]
pub struct Group {
    pub nodes: Vec<u32>,
}

#[derive(Debug, Default)]
pub struct Found {
    pub groups: Vec<Group>,
    /// Files that could not be read or are not as they were scanned.
    pub unread: usize,
}

#[derive(Debug)]
pub struct Cancelled;

/// Opens a file to compare its content. `None` for what must not be compared: links, content that is
/// only in the cloud (reading it would download it) and files with several names, because removing
/// one name frees nothing.
pub fn open(path: &str, share: u32) -> io::Result<Option<File>> {
    let path = if path.starts_with(r"\\?\") { path.into() } else { format!(r"\\?\{path}") };
    let file = OpenOptions::new()
        .read(true)
        .share_mode(share)
        .custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_SEQUENTIAL_SCAN).0)
        .open(path)?;
    let meta = file.metadata()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }?;
    let fine = meta.is_file() && meta.file_attributes() & NOT_HERE == 0 && info.nNumberOfLinks == 1;
    Ok(fine.then_some(file))
}

/// Hash of the whole file. `None` if cancelled.
pub fn digest(file: &mut File, cancel: &AtomicBool, read: &mut dyn FnMut(u64)) -> io::Result<Option<Hash>> {
    file.seek(SeekFrom::Start(0))?;
    let mut hasher = Hasher::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        if cancel.load(Relaxed) {
            return Ok(None);
        }
        match file.read(&mut buf) {
            Ok(0) => return Ok(Some(hasher.finalize())),
            Ok(n) => {
                hasher.update(&buf[..n]);
                read(n as u64);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

fn edges(file: &mut File, size: u64) -> io::Result<Hash> {
    let mut hasher = Hasher::new();
    hasher.update(&size.to_le_bytes());
    let mut buf = Vec::new();
    for at in [0, size.saturating_sub(EDGE)] {
        file.seek(SeekFrom::Start(at))?;
        buf.clear();
        file.by_ref().take(EDGE).read_to_end(&mut buf)?;
        hasher.update(&buf);
    }
    Ok(hasher.finalize())
}

/// Looks at files of `least` bytes or more. `skip` leaves out a file or a whole folder, `blocked` a path.
pub fn find(
    tree: &Tree,
    least: u64,
    skip: &dyn Fn(u32) -> bool,
    blocked: &(dyn Fn(&str) -> bool + Sync),
    progress: &Progress,
) -> Result<Found, Cancelled> {
    let mut files: Vec<(u64, u32)> = Vec::new();
    let mut todo = vec![0u32];
    while let Some(i) = todo.pop() {
        let e = tree.entry(i);
        if e.flags & (flags::LINK | flags::CLOUD | flags::HARDLINK) != 0 || skip(i) {
            continue;
        }
        if e.flags & flags::DIR != 0 {
            todo.extend(tree.children(i));
        } else if e.size >= least.max(1) {
            files.push((e.size, i));
        }
    }
    files.sort_unstable();

    let nodes: Vec<u32> = files.chunk_by(|a, b| a.0 == b.0).filter(|c| c.len() > 1).flatten().map(|f| f.1).collect();
    let (alike, unread) = same(tree, &nodes, EDGE_THREADS, progress, &|f, i| match blocked(&tree.path(i)) {
        true => Ok(None),
        false => edges(f, tree.entry(i).size).map(Some),
    })?;
    let nodes = alike.concat();
    progress.total.store(nodes.iter().map(|&i| tree.entry(i).size).sum(), Relaxed);
    let (groups, unread_later) = same(tree, &nodes, READ_THREADS, progress, &|f, _| {
        digest(f, &progress.cancel, &mut |n| {
            progress.done.fetch_add(n, Relaxed);
        })
    })?;
    Ok(Found { groups: groups.into_iter().map(|nodes| Group { nodes }).collect(), unread: unread + unread_later })
}

type Key<'a> = dyn Fn(&mut File, u32) -> io::Result<Option<Hash>> + Sync + 'a;

/// Groups of two or more files with the same key, and how many files failed. A key of `None` leaves the file out.
fn same(tree: &Tree, nodes: &[u32], threads: usize, progress: &Progress, key: &Key) -> Result<(Vec<Vec<u32>>, usize), Cancelled> {
    let one = |i: u32| {
        let e = tree.entry(i);
        let Some(mut f) = open(&tree.path(i), SHARE_ALL)? else { return Ok(None) };
        let m = f.metadata()?;
        if m.file_size() != e.size || m.last_write_time() != e.mtime {
            return Err(io::Error::other("changed after the scan"));
        }
        key(&mut f, i)
    };
    let next = AtomicUsize::new(0);
    let work = || {
        let mut out = Vec::new();
        while let Some(&i) = nodes.get(next.fetch_add(1, Relaxed)).filter(|_| !progress.cancel.load(Relaxed)) {
            out.push((i, one(i)));
        }
        out
    };
    let keys: Vec<(u32, io::Result<Option<Hash>>)> = std::thread::scope(|s| {
        let all: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        all.into_iter().flat_map(|t| t.join().expect("a search thread stopped unexpectedly")).collect()
    });
    if progress.cancel.load(Relaxed) {
        return Err(Cancelled);
    }
    let mut groups: HashMap<Hash, Vec<u32>> = HashMap::new();
    let mut unread = 0;
    for (i, k) in keys {
        match k {
            Ok(Some(h)) => groups.entry(h).or_default().push(i),
            Ok(None) => {}
            Err(_) => unread += 1,
        }
    }
    let mut groups: Vec<Vec<u32>> = groups.into_values().filter(|g| g.len() > 1).collect();
    groups.iter_mut().for_each(|g| g.sort_unstable());
    groups.sort_unstable();
    Ok((groups, unread))
}
