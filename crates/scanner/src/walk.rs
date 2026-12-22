//! Parallel directory walk. Works on any file system and needs no admin rights.

use crate::tree::{flags, Builder, Entry};
use crate::{Error, Progress, Scan};
use std::collections::HashSet;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::*;

const BUF: usize = 64 * 1024;
const ATTR_CLOUD: u32 = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
/// Set on reparse tags that stand for another path: junctions, symlinks, mount points.
const NAME_SURROGATE: u32 = 0x2000_0000;

struct Raw {
    name: String,
    size: u64,
    alloc: u64,
    mtime: u64,
    attrs: u32,
    tag: u32,
    id: u64,
}

pub(crate) fn entry_flags(attrs: u32, tag: u32) -> u8 {
    let mut f = 0;
    if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
        f |= flags::DIR;
    }
    if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 && tag & NAME_SURROGATE != 0 {
        f |= flags::LINK;
    }
    if attrs & ATTR_CLOUD != 0 {
        f |= flags::CLOUD;
    }
    if attrs & FILE_ATTRIBUTE_SYSTEM != 0 {
        f |= flags::SYSTEM;
    }
    f
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// `path` must already carry the `\\?\` prefix.
fn list(path: &str, is_reparse: bool) -> Result<Vec<Raw>, u32> {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    // A folder swapped for a junction after it was listed must not be followed.
    let extra = if is_reparse { 0 } else { FILE_FLAG_OPEN_REPARSE_POINT };
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | extra,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(unsafe { GetLastError() });
    }
    let h = Handle(h);
    let mut buf = vec![0u64; BUF / 8]; // u64 keeps the records aligned
    let mut out = Vec::new();
    loop {
        let ok = unsafe {
            GetFileInformationByHandleEx(h.0, FileIdBothDirectoryInfo, buf.as_mut_ptr() as *mut c_void, BUF as u32)
        };
        if ok == 0 {
            let e = unsafe { GetLastError() };
            return if e == ERROR_NO_MORE_FILES { Ok(out) } else { Err(e) };
        }
        let mut p = buf.as_ptr() as *const u8;
        loop {
            // SAFETY: the kernel fills the buffer with 8-aligned records chained by NextEntryOffset.
            let (r, name) = unsafe {
                let r = &*(p as *const FILE_ID_BOTH_DIR_INFO);
                let first = std::ptr::addr_of!((*(p as *const FILE_ID_BOTH_DIR_INFO)).FileName) as *const u16;
                (r, std::slice::from_raw_parts(first, r.FileNameLength as usize / 2))
            };
            if name != [46] && name != [46, 46] {
                out.push(Raw {
                    name: String::from_utf16_lossy(name),
                    size: r.EndOfFile.max(0) as u64,
                    alloc: r.AllocationSize.max(0) as u64,
                    mtime: r.LastWriteTime.max(0) as u64,
                    attrs: r.FileAttributes,
                    tag: if r.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 { r.EaSize } else { 0 },
                    id: r.FileId as u64,
                });
            }
            if r.NextEntryOffset == 0 {
                break;
            }
            p = unsafe { p.add(r.NextEntryOffset as usize) };
        }
    }
}

struct Shared<'a> {
    b: Mutex<(Builder, HashSet<u64>)>,
    unreadable: Mutex<Vec<String>>,
    progress: &'a Progress,
    dedupe: bool,
}

fn visit<'s>(s: &'s Shared<'s>, scope: &rayon::Scope<'s>, path: String, idx: u32, is_reparse: bool) {
    if s.progress.cancel.load(Relaxed) {
        return;
    }
    let items = match list(&path, is_reparse) {
        Ok(v) => v,
        Err(_) => {
            s.b.lock().unwrap().0.entry_mut(idx).flags |= flags::UNREADABLE;
            s.unreadable.lock().unwrap().push(path.trim_start_matches(r"\\?\").to_string());
            return;
        }
    };
    let (mut files, mut bytes) = (0, 0);
    let mut subdirs = Vec::new();
    {
        let mut g = s.b.lock().unwrap();
        for r in &items {
            let mut e = Entry { parent: idx, size: r.size, alloc: r.alloc, mtime: r.mtime, flags: entry_flags(r.attrs, r.tag) };
            if e.flags & (flags::DIR | flags::LINK) != 0 {
                (e.size, e.alloc) = (0, 0);
            } else if s.dedupe && !g.1.insert(r.id) {
                (e.size, e.alloc) = (0, 0);
                e.flags |= flags::HARDLINK;
            }
            let is_dir = e.flags & flags::DIR != 0;
            if !is_dir {
                files += 1;
                bytes += e.alloc;
            }
            let descend = is_dir && e.flags & flags::LINK == 0;
            let i = g.0.push(&r.name, e);
            if descend {
                subdirs.push((i, r.name.as_str(), r.attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0));
            }
        }
    }
    s.progress.files.fetch_add(files, Relaxed);
    s.progress.bytes.fetch_add(bytes, Relaxed);
    for (i, name, rp) in subdirs {
        let sep = if path.ends_with('\\') { "" } else { "\\" };
        let child = format!("{path}{sep}{name}");
        scope.spawn(move |sc| visit(s, sc, child, i, rp));
    }
}

fn verbatim(path: &str) -> String {
    if path.starts_with(r"\\?\") {
        path.to_string()
    } else if let Some(unc) = path.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{unc}")
    } else {
        format!(r"\\?\{path}")
    }
}

/// File IDs are only reliable for spotting hard links on these file systems.
fn has_stable_ids(path: &Path) -> bool {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut vol = [0u16; 512];
    let mut fs = [0u16; 32];
    unsafe {
        GetVolumePathNameW(wide.as_ptr(), vol.as_mut_ptr(), 512) != 0
            && GetVolumeInformationW(
                vol.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs.as_mut_ptr(),
                32,
            ) != 0
            && String::from_utf16_lossy(&fs).starts_with("NTFS")
    }
}

pub fn scan(root: &Path, progress: &Progress) -> Result<Scan, Error> {
    let root = std::path::absolute(root).map_err(Error::Io)?;
    let shown = root.to_string_lossy().into_owned();
    if !root.is_dir() {
        return Err(Error::NotADirectory(shown));
    }
    let s = Shared {
        b: Mutex::new((Builder::new(&shown), HashSet::new())),
        unreadable: Mutex::new(Vec::new()),
        progress,
        dedupe: has_stable_ids(&root),
    };
    // Listing is I/O bound, so more threads than cores helps.
    let threads = std::thread::available_parallelism().map_or(8, |n| n.get() * 2).min(32);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|e| Error::Other(e.to_string()))?;
    let start = verbatim(&shown);
    pool.scope(|sc| visit(&s, sc, start, 0, true));
    if progress.cancel.load(Relaxed) {
        return Err(Error::Cancelled);
    }
    let mut unreadable = s.unreadable.into_inner().unwrap();
    unreadable.sort();
    Ok(Scan { tree: s.b.into_inner().unwrap().0.finish(), unreadable })
}
