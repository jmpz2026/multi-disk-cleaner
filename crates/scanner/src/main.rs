//! Test CLI: `mdc-scan <folder>` or `mdc-scan C --fast`. `--seconds N` gives up after N seconds.

use mdc_scanner::{helper, tree::flags, walk, Error, Progress};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

fn gib(n: u64) -> f64 {
    n as f64 / (1u64 << 30) as f64
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == helper::ARG) {
        std::process::exit(helper::run(&args[1..]));
    }
    let Some(target) = args.first() else {
        eprintln!("usage: mdc-scan <folder> | mdc-scan <drive letter> --fast");
        std::process::exit(2);
    };
    let limit = args.iter().position(|a| a == "--seconds").and_then(|i| args.get(i + 1)?.parse().ok());
    if let Err(e) = report(target, args.iter().any(|a| a == "--fast"), limit) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn report(target: &str, fast: bool, limit: Option<u64>) -> Result<(), Error> {
    let progress = Progress::default();
    let start = Instant::now();
    let done = AtomicBool::new(false);
    let scan = std::thread::scope(|s| {
        s.spawn(|| {
            let mut next = 5;
            while !done.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                let secs = start.elapsed().as_secs();
                if secs >= next {
                    next += 5;
                    let (n, b) = (progress.files.load(Relaxed), progress.bytes.load(Relaxed));
                    eprintln!("{secs:>4} s  {n} files  {:.1} GiB", gib(b));
                }
                if limit.is_some_and(|l| secs >= l) {
                    progress.cancel.store(true, Relaxed);
                }
            }
        });
        let r = if fast {
            helper::scan_elevated(target.chars().next().unwrap_or('C'), &progress)
        } else {
            walk::scan(Path::new(target), &progress)
        };
        done.store(true, Relaxed);
        r
    })?;
    let took = start.elapsed().as_secs_f64();
    let t = &scan.tree;
    let root = t.entry(0);
    println!("{}  {} files, {} entries, {took:.2} s", t.name(0), t.files(0), t.len());
    println!("size {:.2} GiB, on disk {:.2} GiB", gib(root.size), gib(root.alloc));
    println!("unreadable folders {}, orphans {}", scan.unreadable.len(), t.orphans);

    if t.name(0).len() == 3 {
        let w: Vec<u16> = t.name(0).encode_utf16().chain([0]).collect();
        let (mut total, mut free) = (0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) } != 0 {
            let used = total - free;
            println!("volume used {:.2} GiB, scan covers {:.2} %", gib(used), root.alloc as f64 * 100.0 / used as f64);
        }
    }
    let mut mem = PROCESS_MEMORY_COUNTERS::default();
    let cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut mem, cb) } != 0 {
        println!("peak memory {} MiB", mem.PeakWorkingSetSize >> 20);
    }
    for &k in t.children(0).iter().take(15) {
        let e = t.entry(k);
        let mark = if e.flags & flags::UNREADABLE != 0 { " (unreadable)" } else { "" };
        println!("{:>10.2} GiB  {}{mark}", gib(e.alloc), t.name(k));
    }
    Ok(())
}
