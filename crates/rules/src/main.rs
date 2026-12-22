//! Test CLI: `mdc-rules <folder> [--fast] [--list] [--winapp2 <file>]`. Read only.

use mdc_rules::{classify, engine::RuleSet, rule, winapp2, Env, Protected, Verdict};
use mdc_scanner::{helper, walk, Progress};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == helper::ARG) {
        std::process::exit(helper::run(&args[1..]));
    }
    if args.is_empty() {
        eprintln!("usage: mdc-rules <folder> [--fast] [--list] [--winapp2 <file>]");
        std::process::exit(2);
    }
    if let Err(e) = run(&args) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn winapp2_file(args: &[String]) -> Option<PathBuf> {
    if let Some(i) = args.iter().position(|a| a == "--winapp2") {
        return args.get(i + 1).map(PathBuf::from);
    }
    let beside = std::env::current_exe().ok()?.parent()?.join("rules/winapp2/Winapp2.ini");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules/winapp2/Winapp2.ini");
    [beside, source].into_iter().find(|p| p.exists())
}

fn run(args: &[String]) -> Result<(), String> {
    let env = Env::system().ok_or("Windows did not report the known folders")?;
    let own = rule::builtin();
    let start = Instant::now();
    let extra = match winapp2_file(args) {
        Some(f) => {
            let text = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
            winapp2::import(&text, &env, &Protected::new(&env), &winapp2::System, own.len())
        }
        None => Default::default(),
    };
    println!("winapp2 {:?}, {:.2} s", extra.stats, start.elapsed().as_secs_f64());
    let set = RuleSet::new(&env, own, extra)?;

    let p = Progress::default();
    let start = Instant::now();
    let scan = if args.iter().any(|a| a == "--fast") {
        helper::scan_elevated(args[0].chars().next().unwrap_or('C'), &p)
    } else {
        walk::scan(Path::new(&args[0]), &p)
    }
    .map_err(|e| e.to_string())?;
    let t = &scan.tree;
    println!("scan {} entries, {:.2} s", t.len(), start.elapsed().as_secs_f64());

    let start = Instant::now();
    let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs();
    let now = (unix + 11_644_473_600) * 10_000_000;
    let hits = classify(&set, t, now, &|p| std::fs::read_to_string(p).ok());
    println!("classify {} hits, {:.2} s", hits.len(), start.elapsed().as_secs_f64());

    let gib = |n: u64| n as f64 / (1u64 << 30) as f64;
    let mut groups: HashMap<(Verdict, u32), (u64, usize, u32)> = HashMap::new();
    for h in &hits {
        let g = groups.entry((h.verdict, h.rule)).or_default();
        let size = t.entry(h.node).alloc;
        if g.1 == 0 || size > t.entry(g.2).alloc {
            g.2 = h.node;
        }
        g.0 += size;
        g.1 += 1;
    }
    let mut rows: Vec<_> = groups.into_iter().collect();
    rows.sort_by_key(|((v, _), g)| (*v, std::cmp::Reverse(g.0)));
    for v in [Verdict::Safe, Verdict::Review, Verdict::Keep] {
        let of: Vec<_> = rows.iter().filter(|r| r.0 .0 == v).collect();
        println!("\n{v:?}: {:.2} GiB", gib(of.iter().map(|r| r.1 .0).sum()));
        for ((_, r), (size, n, top)) in of.iter().take(25) {
            println!("{:>9.2} GiB {n:>6}  {}  e.g. {}", gib(*size), set.rules[*r as usize].id, t.path(*top));
        }
    }
    if args.iter().any(|a| a == "--list") {
        for h in &hits {
            println!("{:?}\t{}\t{}\t{}", h.verdict, t.entry(h.node).alloc, set.rules[h.rule as usize].id, t.path(h.node));
        }
    }
    Ok(())
}
