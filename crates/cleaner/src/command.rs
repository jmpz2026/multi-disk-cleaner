//! Runs the fixed list of official commands. What they delete does not go to the Recycle Bin.

use mdc_rules::rule::Command as Official;
use std::ffi::OsStr;
use std::io::{self, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const TAIL: usize = 4096;

/// What the confirmation must say, in Spanish and English.
pub fn warning(c: Official) -> (&'static str, &'static str) {
    match c {
        Official::NpmCacheClean => ("Borra toda la caché de npm.", "Deletes the whole npm cache."),
        Official::PipCachePurge => ("Borra toda la caché de pip.", "Deletes the whole pip cache."),
        Official::NugetClear => (
            "Borra los paquetes, la caché HTTP y los temporales de NuGet. Los paquetes instalados a mano no se pueden descargar otra vez.",
            "Deletes the NuGet packages, HTTP cache and temporary files. Packages installed by hand cannot be downloaded again.",
        ),
        Official::GoModcache => ("Borra todos los módulos descargados de Go.", "Deletes all downloaded Go modules."),
        Official::DockerPrune => (
            "Borra los contenedores detenidos y sus datos internos, las redes sin uso, las imágenes sin etiqueta y la caché de compilación. No borra volúmenes. El disco virtual puede no reducirse.",
            "Deletes stopped containers and the data inside them, unused networks, untagged images and build cache. Volumes stay. The virtual disk may not shrink.",
        ),
    }
}

/// Looks only in absolute `PATH` folders, never in the current one.
pub fn find(program: &str, path_var: &OsStr) -> Option<PathBuf> {
    let dirs = std::env::split_paths(path_var).filter(|d| d.is_absolute());
    dirs.flat_map(|d| ["exe", "cmd"].map(|x| d.join(format!("{program}.{x}")))).find(|p| p.is_file())
}

pub struct Done {
    /// `None` if it was cancelled.
    pub code: Option<i32>,
    /// End of what it printed.
    pub output: String,
}

/// Closing it ends the process and everything it started.
struct Job(HANDLE);

impl Job {
    fn new() -> windows_core::Result<Job> {
        unsafe {
            let job = Job(CreateJobObjectW(None, None)?);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of_val(&info) as u32;
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &info as *const _ as _, size)?;
            Ok(job)
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn tail(mut r: impl Read) -> Vec<u8> {
    let (mut keep, mut buf) = (Vec::new(), [0u8; 4096]);
    while let Ok(n @ 1..) = r.read(&mut buf) {
        keep.extend_from_slice(&buf[..n]);
        let extra = keep.len().saturating_sub(TAIL);
        keep.drain(..extra);
    }
    keep
}

pub fn run(program: &Path, args: &[&str], cancel: &AtomicBool) -> io::Result<Done> {
    // npm, dotnet and others read settings from the current folder, so it is a neutral one.
    let dir = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let job = Job::new()?;
    let mut child = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()?;
    if let Err(e) = unsafe { AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())) } {
        // An error here can also mean that it already finished.
        if child.try_wait()?.is_none() {
            child.kill()?;
            return Err(e.into());
        }
    }
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let out = std::thread::spawn(move || out.map(tail).unwrap_or_default());
    let err = std::thread::spawn(move || err.map(tail).unwrap_or_default());
    let code = loop {
        if let Some(s) = child.try_wait()? {
            break Some(s.code().unwrap_or(-1));
        }
        if cancel.load(Relaxed) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    drop(job);
    child.wait()?;
    let mut text = out.join().unwrap_or_default();
    text.extend(err.join().unwrap_or_default());
    Ok(Done { code, output: String::from_utf8_lossy(&text).trim().to_string() })
}
