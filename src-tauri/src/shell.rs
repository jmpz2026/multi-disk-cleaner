//! The few things the app asks Windows Explorer to do.

use windows::core::{w, PCWSTR};
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const DRIVE_FIXED: u32 = 3;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Volume {
    pub letter: char,
    pub label: String,
    pub format: String,
    /// Tells apart two drives that use the same letter on different days.
    pub serial: u32,
}

/// Fixed drives that are ready.
pub fn volumes() -> Vec<Volume> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u8 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i) as char;
        let root = wide(&format!("{letter}:\\"));
        let root = PCWSTR(root.as_ptr());
        let (mut label, mut format) = ([0u16; 261], [0u16; 261]);
        let mut serial = 0;
        let ready = unsafe {
            GetDriveTypeW(root) == DRIVE_FIXED
                && GetVolumeInformationW(root, Some(&mut label), Some(&mut serial), None, None, Some(&mut format)).is_ok()
        };
        if ready {
            let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]);
            out.push(Volume { letter, label: text(&label), format: text(&format), serial });
        }
    }
    out
}

pub fn open_bin() -> bool {
    let r = unsafe { ShellExecuteW(None, w!("open"), w!("shell:RecycleBinFolder"), None, None, SW_SHOWNORMAL) };
    r.0 as isize > 32
}

/// Selects the item in Explorer. It never opens or runs the item itself.
pub fn reveal(path: &str) -> bool {
    let path = wide(path);
    // COM needs a thread whose mode nobody else has chosen.
    let work = move || unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return false;
        }
        let id = ILCreateFromPathW(PCWSTR(path.as_ptr()));
        let ok = !id.is_null() && SHOpenFolderAndSelectItems(id, None, 0).is_ok();
        ILFree(Some(id));
        CoUninitialize();
        ok
    };
    std::thread::spawn(work).join().unwrap_or(false)
}
