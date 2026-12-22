//! Room left in the Recycle Bin. When it is full, Windows silently drops its oldest items.

use crate::{wide, Reason};
use std::ffi::c_void;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
use windows_core::PCWSTR;

const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";
const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
const DRIVE_FIXED: u32 = 3;

#[derive(Clone, Copy, Debug)]
pub struct Bin {
    pub capacity: u64,
    pub used: u64,
}

impl Bin {
    pub fn fits(&self, size: u64) -> bool {
        self.used.checked_add(size).is_some_and(|n| n < self.capacity)
    }
}

fn dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let (key, name) = (wide(key), wide(name));
    let (mut v, mut len) = (0u32, 4u32);
    let out = Some(&mut v as *mut u32 as *mut c_void);
    let r = unsafe { RegGetValueW(root, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_DWORD, None, out, Some(&mut len)) };
    r.is_ok().then_some(v)
}

fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

/// Root of the volume that holds `path`, such as `C:\`.
pub fn volume(path: &str) -> Option<String> {
    let mut buf = [0u16; 512];
    unsafe { GetVolumePathNameW(PCWSTR(wide(path).as_ptr()), &mut buf) }.ok()?;
    Some(text(&buf))
}

/// Total and free bytes of the volume that holds `path`.
pub fn space(path: &str) -> Option<(u64, u64)> {
    let (mut total, mut free) = (0, 0);
    let root = wide(&volume(path)?);
    unsafe { GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), None, Some(&mut total), Some(&mut free)) }.ok()?;
    Some((total, free))
}

pub fn query(root: &str) -> Result<Bin, Reason> {
    let w = wide(root);
    if unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) } != DRIVE_FIXED {
        return Err(Reason::NoBin);
    }
    let mut guid = [0u16; 64];
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(w.as_ptr()), &mut guid) }.map_err(|_| Reason::NoBin)?;
    let guid = text(&guid);
    let id = guid.find('{').and_then(|i| guid.get(i..i + 38)).ok_or(Reason::NoBin)?;
    let key = format!("{EXPLORER}\\{id}");
    let roots = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE];
    let off = roots.iter().any(|&r| dword(r, POLICY, "NoRecycleFiles").is_some_and(|v| v != 0));
    if off || dword(HKEY_CURRENT_USER, &key, "NukeOnDelete").is_some_and(|v| v != 0) {
        return Err(Reason::BinDisabled);
    }
    let (total, _) = space(root).ok_or(Reason::NoBin)?;
    // Windows writes the setting on first use. Its own default is never below 5 %.
    let mut capacity = dword(HKEY_CURRENT_USER, &key, "MaxCapacity").map_or(total / 20, |mb| u64::from(mb) << 20);
    for r in roots {
        if let Some(percent) = dword(r, POLICY, "RecycleBinSize") {
            capacity = capacity.min(total / 100 * u64::from(percent.min(100)));
        }
    }
    let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR(w.as_ptr()), &mut info) }.map_err(|_| Reason::NoBin)?;
    Ok(Bin { capacity, used: { info.i64Size }.max(0) as u64 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_counts_what_is_already_there() {
        let b = Bin { capacity: 100, used: 60 };
        assert!(b.fits(39) && !b.fits(40) && !b.fits(u64::MAX));
    }
}
