//! Last check before acting: the item is still what was scanned, and where it was scanned.

use crate::{wide, Reason};
use mdc_rules::{paths, Protected};
use mdc_scanner::tree::{flags, Tree};
use mdc_scanner::{walk, Progress};
use std::collections::HashMap;
use std::fs::{File, Metadata, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::CloudFilters::{CfGetSyncRootInfoByPath, CF_SYNC_ROOT_BASIC_INFO, CF_SYNC_ROOT_INFO_BASIC};
use windows::Win32::Storage::FileSystem::*;
use windows_core::PCWSTR;

/// Limit for the item itself. Longer paths inside a folder are fine: the bin renames the folder,
/// and restoring one was checked on Windows 11.
const MAX_PATH: usize = 259;

/// Keeps the parent folders open so they cannot be renamed or replaced meanwhile.
pub struct Held {
    _parents: Vec<File>,
    /// Logical size as the bin counts it: every hard link name adds its full size.
    pub size: u64,
}

pub(crate) fn verbatim(path: &str) -> String {
    if path.starts_with(r"\\?\") { path.into() } else { format!(r"\\?\{path}") }
}

fn open(path: &str, access: u32, share: FILE_SHARE_MODE) -> std::io::Result<File> {
    OpenOptions::new()
        .access_mode(access)
        .share_mode(share.0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(verbatim(path))
}

fn final_path(f: &File) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let len = unsafe { GetFinalPathNameByHandleW(HANDLE(f.as_raw_handle()), &mut buf, FILE_NAME_NORMALIZED) } as usize;
    (len > 0 && len < buf.len()).then(|| String::from_utf16(&buf[..len]).ok())?
}

/// Win32 drops trailing dots and spaces, so such a name could reach its neighbour.
fn unsafe_name(name: &str) -> bool {
    name.ends_with(['.', ' ']) || name.contains('\u{fffd}')
}

/// True inside OneDrive and similar: deleting here also deletes the cloud copy.
pub fn is_synced(path: &str) -> bool {
    let w = wide(path);
    let mut info = CF_SYNC_ROOT_BASIC_INFO::default();
    let size = std::mem::size_of_val(&info) as u32;
    unsafe { CfGetSyncRootInfoByPath(PCWSTR(w.as_ptr()), CF_SYNC_ROOT_INFO_BASIC, &mut info as *mut _ as _, size, None) }.is_ok()
}

/// Checks `node` of the scan against the disk. Read only.
pub fn check(guard: &Protected, tree: &Tree, node: u32) -> Result<Held, Reason> {
    let path = tree.path(node);
    if guard.blocks(&path) {
        return Err(Reason::Protected);
    }
    if path.split('\\').any(unsafe_name) {
        return Err(Reason::UnsafeName);
    }
    if path.encode_utf16().count() > MAX_PATH {
        return Err(Reason::TooLong(path));
    }
    let mut parents = Vec::new();
    for up in Path::new(&path).ancestors().skip(1) {
        let up = up.to_string_lossy();
        // Without FILE_SHARE_DELETE nobody can rename or remove the folder while it is open.
        let f = open(&up, FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE);
        parents.push(f.map_err(|_| Reason::ParentBusy(up.into_owned()))?);
    }
    let item = open(&path, FILE_READ_ATTRIBUTES.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { Reason::Gone } else { Reason::Unreadable(path.clone()) })?;
    let meta = item.metadata().map_err(|_| Reason::Unreadable(path.clone()))?;
    if meta.file_type().is_symlink() {
        return Err(Reason::Link);
    }
    let real = final_path(&item).ok_or(Reason::Redirected)?;
    if paths::normalize(&real) != paths::resolve(&path) {
        return Err(Reason::Redirected);
    }
    if guard.blocks(&real) {
        return Err(Reason::Protected);
    }
    if meta.is_dir() != tree.is_dir(node) {
        return Err(Reason::Changed(path));
    }
    let size = if meta.is_dir() {
        let scan = walk::scan(Path::new(&verbatim(&path)), &Progress::default()).map_err(|_| Reason::Unreadable(path.clone()))?;
        if let Some(p) = scan.unreadable.first() {
            return Err(Reason::Unreadable(p.clone()));
        }
        scan.tree.entry(0).size + same(tree, node, &scan.tree)?
    } else {
        if meta.file_attributes() & CLOUD_ONLY != 0 {
            return Err(Reason::CloudOnly);
        }
        if !same_file(tree, node, &meta) {
            return Err(Reason::Changed(path));
        }
        meta.file_size()
    };
    Ok(Held { _parents: parents, size })
}

const CLOUD_ONLY: u32 = FILE_ATTRIBUTE_OFFLINE.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0;

fn same_file(tree: &Tree, node: u32, now: &Metadata) -> bool {
    let e = tree.entry(node);
    // An extra hard link name is stored with size 0.
    (e.flags & flags::HARDLINK != 0 || e.size == now.file_size()) && e.mtime == now.last_write_time()
}

/// Entry by entry, because totals differ between scan modes and with hard links.
/// Returns the size of the repeated hard link names, which `new` stores as 0.
fn same(old: &Tree, root: u32, new: &Tree) -> Result<u64, Reason> {
    let mut repeated = 0u64;
    let kind = flags::DIR | flags::LINK;
    let mut todo = vec![(root, 0u32)];
    while let Some((a, b)) = todo.pop() {
        let (ka, kb) = (old.children(a), new.children(b));
        let names: HashMap<&str, u32> = ka.iter().map(|&k| (old.name(k), k)).collect();
        for &y in kb {
            let path = || format!("{}\\{}", old.path(a), new.name(y));
            let Some(&x) = names.get(new.name(y)) else { return Err(Reason::Changed(path())) };
            let (ex, ey) = (old.entry(x), new.entry(y));
            if ey.flags & flags::CLOUD != 0 {
                return Err(Reason::CloudOnly);
            }
            if ex.flags & kind != ey.flags & kind {
                return Err(Reason::Changed(path()));
            }
            if unsafe_name(new.name(y)) {
                return Err(Reason::UnsafeName);
            }
            if ey.flags & flags::LINK != 0 {
                continue;
            }
            if ey.flags & flags::DIR != 0 {
                todo.push((x, y));
                continue;
            }
            if ey.flags & flags::HARDLINK != 0 {
                let m = std::fs::symlink_metadata(verbatim(&path())).map_err(|_| Reason::Unreadable(path()))?;
                repeated = repeated.saturating_add(m.file_size());
            }
            let linked = (ex.flags | ey.flags) & flags::HARDLINK != 0;
            if (!linked && ex.size != ey.size) || ex.mtime != ey.mtime {
                // Folder listings can lag behind the file itself, and the fast scan reads the file.
                let fresh = std::fs::symlink_metadata(verbatim(&path()));
                if !fresh.is_ok_and(|m| same_file(old, x, &m)) {
                    return Err(Reason::Changed(path()));
                }
            }
        }
        if ka.len() != kb.len() {
            return Err(Reason::Changed(old.path(a)));
        }
    }
    Ok(repeated)
}
