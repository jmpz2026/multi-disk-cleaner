//! Times a search on a real folder and stops after a limit. Only prints totals.
//! cargo run --release -p mdc-dupes --example measure -- <folder> <seconds>

use mdc_dupes::{find, Progress, LEAST};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let limit = Duration::from_secs(args[2].parse().unwrap());
    let start = Instant::now();
    let tree = mdc_scanner::walk::scan(Path::new(&args[1]), &Default::default()).unwrap().tree;
    println!("scan: {:.1} s, {} files", start.elapsed().as_secs_f32(), tree.files(0));
    let p = Progress::default();
    std::thread::scope(|s| {
        let search = s.spawn(|| find(&tree, LEAST, &|_| false, &|_| false, &p));
        let (start, mut chosen) = (Instant::now(), None);
        while !search.is_finished() {
            if chosen.is_none() && p.total.load(Relaxed) > 0 {
                chosen = Some(start.elapsed());
            }
            if start.elapsed() > limit {
                p.cancel.store(true, Relaxed);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let mib = |n: u64| n >> 20;
        println!("candidates chosen after {chosen:?}, ended after {:.1?}", start.elapsed());
        println!("read {} of {} MiB", mib(p.done.load(Relaxed)), mib(p.total.load(Relaxed)));
        match search.join().unwrap() {
            Ok(f) => println!("{} groups, {} files not compared", f.groups.len(), f.unread),
            Err(_) => println!("stopped by the limit"),
        }
    });
}
