//! Short-lived elevated helper. The app stays unelevated: it relaunches its own executable with
//! `--scan-helper`, which only reads the volume and sends the result through a named pipe.

use crate::tree::Builder;
use crate::{mft, Error, Progress, Scan};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Pipes::*;
use windows_sys::Win32::System::Threading::{GetProcessId, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub const ARG: &str = "--scan-helper";
const PROGRESS: u8 = 1;
const TREE: u8 = 2;
const FAILED: u8 = 3;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn pipe_path(token: &str) -> String {
    format!(r"\\.\pipe\multi-disk-cleaner-{token}")
}

fn valid(letter: &str, token: &str) -> Option<char> {
    let c = letter.chars().next().filter(|c| c.is_ascii_alphabetic() && letter.len() == 1)?;
    (token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit())).then_some(c.to_ascii_uppercase())
}

/// Entry point of the elevated process. Returns its exit code.
pub fn run(args: &[String]) -> i32 {
    let [letter, token] = args else { return 2 };
    let Some(letter) = valid(letter, token) else { return 2 };
    // Identification level: whoever owns the pipe cannot act with our administrator token.
    let pipe = std::fs::OpenOptions::new()
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(pipe_path(token));
    let Ok(pipe) = pipe else { return 3 };
    match send(letter, &mut BufWriter::with_capacity(1 << 18, pipe)) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

fn send(letter: char, w: &mut impl Write) -> io::Result<()> {
    let progress = Progress::default();
    let result = mft::scan_volume(letter, &progress, || {
        let ok = w
            .write_all(&[PROGRESS])
            .and_then(|_| w.write_all(&progress.files.load(Relaxed).to_le_bytes()))
            .and_then(|_| w.write_all(&progress.bytes.load(Relaxed).to_le_bytes()))
            .and_then(|_| w.flush());
        if ok.is_err() {
            progress.cancel.store(true, Relaxed); // the app closed or cancelled
        }
    });
    match result {
        Ok(b) => {
            w.write_all(&[TREE])?;
            b.write_to(w)?;
        }
        Err(e) => {
            let m = e.to_string();
            w.write_all(&[FAILED])?;
            w.write_all(&(m.len() as u32).to_le_bytes())?;
            w.write_all(m.as_bytes())?;
        }
    }
    w.flush()
}

fn receive(r: &mut impl Read, progress: &Progress) -> Result<Builder, Error> {
    loop {
        if progress.cancel.load(Relaxed) {
            return Err(Error::Cancelled);
        }
        let mut tag = [0u8];
        r.read_exact(&mut tag)?;
        match tag[0] {
            PROGRESS => {
                let mut b = [0u8; 16];
                r.read_exact(&mut b)?;
                progress.files.store(u64::from_le_bytes(b[..8].try_into().unwrap()), Relaxed);
                progress.bytes.store(u64::from_le_bytes(b[8..].try_into().unwrap()), Relaxed);
            }
            TREE => return Ok(Builder::read_from(r)?),
            FAILED => {
                let mut n = [0u8; 4];
                r.read_exact(&mut n)?;
                let mut m = String::new();
                r.take(u32::from_le_bytes(n).min(4096) as u64).read_to_string(&mut m)?;
                return Err(Error::Other(m));
            }
            _ => return Err(Error::Other("unexpected data from the scan helper".into())),
        }
    }
}

/// Creates the pipe. Only this user, administrators and SYSTEM can open it.
fn create_pipe(path: &str) -> Result<File, Error> {
    let mut sd = null_mut();
    let sddl = wide("D:P(A;;GA;;;OW)(A;;GA;;;BA)(A;;GA;;;SY)");
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut sd, null_mut()) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let h = CreateNamedPipeW(
            wide(path).as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            1 << 20,
            0,
            &sa,
        );
        let err = io::Error::last_os_error();
        LocalFree(sd as _);
        if h == INVALID_HANDLE_VALUE {
            return Err(err.into());
        }
        Ok(File::from_raw_handle(h as _))
    }
}

/// Scans a whole NTFS volume through the helper. Windows shows a UAC prompt.
pub fn scan_elevated(letter: char, progress: &Progress) -> Result<Scan, Error> {
    let mut rnd = [0u8; 16];
    if unsafe { BCryptGenRandom(null_mut(), rnd.as_mut_ptr(), 16, BCRYPT_USE_SYSTEM_PREFERRED_RNG) } != 0 {
        return Err(Error::Other("no random source".into()));
    }
    let token: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let letter = valid(&letter.to_string(), &token).ok_or_else(|| Error::Other("bad drive letter".into()))?;
    let path = pipe_path(&token);
    let pipe = create_pipe(&path)?;

    let exe = wide(&std::env::current_exe()?.to_string_lossy());
    let verb = wide("runas");
    let params = wide(&format!("{ARG} {letter} {token}"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: verb.as_ptr(),
        lpFile: exe.as_ptr(),
        lpParameters: params.as_ptr(),
        lpDirectory: null(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        let e = io::Error::last_os_error();
        return Err(if e.raw_os_error() == Some(ERROR_CANCELLED as i32) { Error::Declined } else { e.into() });
    }
    let process = unsafe { OwnedHandle::from_raw_handle(info.hProcess as _) };

    let connected = AtomicBool::new(false);
    let ok = std::thread::scope(|s| {
        // If the helper dies before connecting, connect ourselves to end the wait below.
        s.spawn(|| {
            while !connected.load(Relaxed) {
                if unsafe { WaitForSingleObject(process.as_raw_handle() as _, 50) } == WAIT_OBJECT_0 {
                    let _ = std::fs::OpenOptions::new().write(true).open(&path);
                    return;
                }
            }
        });
        let h = pipe.as_raw_handle() as HANDLE;
        let ok = unsafe { ConnectNamedPipe(h, null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED };
        connected.store(true, Relaxed);
        let mut pid = 0;
        ok && unsafe { GetNamedPipeClientProcessId(h, &mut pid) != 0 && pid == GetProcessId(process.as_raw_handle() as _) }
    });
    if !ok {
        return Err(Error::Other("the scan helper did not connect".into()));
    }
    let b = receive(&mut BufReader::with_capacity(1 << 18, pipe), progress)?;
    Ok(Scan { tree: b.finish(), unreadable: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_arguments_are_strict() {
        let t = "0123456789abcdef0123456789abcdef";
        assert_eq!(valid("c", t), Some('C'));
        for (l, t) in [("C:", t), ("", t), ("1", t), ("C", "..\\evil"), ("C", "")] {
            assert_eq!(valid(l, t), None);
        }
    }

    #[test]
    fn stream_carries_progress_tree_and_errors() {
        let p = Progress::default();
        let mut buf = vec![PROGRESS];
        buf.extend(7u64.to_le_bytes());
        buf.extend(9u64.to_le_bytes());
        buf.push(TREE);
        Builder::new("C:\\").write_to(&mut buf).unwrap();
        assert_eq!(receive(&mut &buf[..], &p).unwrap().finish().len(), 1);
        assert_eq!(p.files.load(Relaxed), 7);

        let mut buf = vec![FAILED, 4, 0, 0, 0];
        buf.extend(b"nope");
        assert_eq!(receive(&mut &buf[..], &p).err().unwrap().to_string(), "nope");
        assert!(receive(&mut &[9u8][..], &p).is_err());
    }
}
