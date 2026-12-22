//! Fast scan: reads the NTFS `$MFT` directly. The process must be elevated.

use crate::tree::{flags, Builder, Entry, NONE};
use crate::walk::entry_flags;
use crate::{Error, Progress};
use ntfs_reader::{ExtentLocation, MftScan, NtfsAttributeType, NtfsFile, NtfsReaderError, Volume, ROOT_RECORD};
use std::sync::atomic::Ordering::Relaxed;

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
/// Sparse or compressed: the size on disk must be added up from the extents.
const ATTR_HOLES: u32 = 0x200 | 0x800;
/// `$BadClus` declares a stream as large as the volume that uses no space.
const BAD_CLUSTERS: u64 = 8;
const UNIX_EPOCH_FILETIME: i128 = 116_444_736_000_000_000;

impl From<NtfsReaderError> for Error {
    fn from(e: NtfsReaderError) -> Self {
        Error::Other(format!("NTFS: {e}"))
    }
}

/// Reads volume `letter`. Parents hold node indexes when this returns.
pub fn scan_volume(letter: char, progress: &Progress, mut tick: impl FnMut()) -> Result<Builder, Error> {
    let volume = Volume::new(format!(r"\\.\{letter}:"))?;
    let cluster = volume.cluster_size();
    let mut scan = MftScan::new(volume)?;
    let mut b = Builder::new(&format!("{letter}:\\"));
    // Record number of each directory -> node index.
    let mut dirs = vec![NONE; scan.record_count() as usize];
    if let Some(root) = dirs.get_mut(ROOT_RECORD as usize) {
        *root = 0;
    }

    let mut first = true;
    while let Some(chunk) = scan.next_chunk()? {
        if progress.cancel.load(Relaxed) {
            return Err(Error::Cancelled);
        }
        if first {
            first = false;
            for n in (0..24).filter(|&n| n != ROOT_RECORD && n != BAD_CLUSTERS) {
                if let Some(f) = chunk.record(n).filter(|f| f.is_used() && !f.is_extension()) {
                    add(&f, cluster, &mut b, &mut dirs, progress, flags::SYSTEM);
                }
            }
        }
        for f in chunk.files() {
            add(&f, cluster, &mut b, &mut dirs, progress, 0);
        }
        tick();
    }

    for i in 1..b.len() as u32 {
        let e = b.entry_mut(i);
        // The wire format needs a valid parent, so orphans point at themselves and are skipped later.
        e.parent = match dirs.get(e.parent as usize) {
            Some(&p) if p != NONE => p,
            _ => i,
        };
    }
    Ok(b)
}

fn add(f: &NtfsFile, cluster: u64, b: &mut Builder, dirs: &mut [u32], progress: &Progress, extra: u8) {
    let info = f.standard_information();
    let mut attrs = info.map_or(0, |i| i.file_attributes()) & !FILE_ATTRIBUTE_DIRECTORY;
    let is_dir = f.is_directory();
    if is_dir {
        attrs |= FILE_ATTRIBUTE_DIRECTORY;
    }
    let mtime = info.map_or(0, |i| {
        (i.modified().unix_timestamp_nanos() / 100 + UNIX_EPOCH_FILETIME).clamp(0, u64::MAX as i128) as u64
    });

    let (mut size, mut alloc, mut tag) = (0, 0, 0);
    for a in f.attributes() {
        match a.attribute_type() {
            Some(NtfsAttributeType::ReparsePoint) => {
                if let Some(t) = a.resident().and_then(|d| d.get(..4)) {
                    tag = u32::from_le_bytes(t.try_into().unwrap());
                }
            }
            Some(NtfsAttributeType::Data) => {
                // Later extents of a split stream carry no size.
                let Some(len) = a.value_size() else { continue };
                let name = a.name();
                if name.is_none() {
                    size = len;
                }
                if !a.is_resident() {
                    alloc += if attrs & ATTR_HOLES != 0 {
                        stored(f, name.as_deref(), len, cluster)
                    } else {
                        len.div_ceil(cluster) * cluster
                    };
                }
            }
            _ => {}
        }
    }
    if tag == 0 {
        attrs &= !FILE_ATTRIBUTE_REPARSE_POINT;
    }
    let fl = entry_flags(attrs, tag) | extra;

    let mut links = f.hard_links().peekable();
    if links.peek().is_none() {
        return;
    }
    for (n, name) in links.enumerate() {
        let mut e = Entry { parent: name.parent_number().min(NONE as u64) as u32, size, alloc, mtime, flags: fl };
        if n > 0 {
            (e.size, e.alloc) = (0, 0);
            e.flags |= flags::HARDLINK;
        }
        let i = b.push(&name.to_string(), e);
        if is_dir {
            if let Some(slot) = dirs.get_mut(f.number() as usize) {
                *slot = i;
            }
            break; // directories cannot have hard links
        }
    }
    if !is_dir {
        progress.files.fetch_add(1, Relaxed);
        progress.bytes.fetch_add(alloc, Relaxed);
    }
}

/// Bytes really stored for a sparse or compressed stream.
fn stored(f: &NtfsFile, name: Option<&std::ffi::OsStr>, len: u64, cluster: u64) -> u64 {
    match f.open_stream(name) {
        Ok(s) => s
            .extents()
            .iter()
            .filter(|x| matches!(x.location, ExtentLocation::Volume { .. }))
            .map(|x| x.length.div_ceil(cluster) * cluster)
            .sum(),
        Err(_) => len,
    }
}
