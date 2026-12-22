//! Test CLI: `mdc-clean <folder> --rule <id> [--command] [--apply]`. Without `--apply` it only shows the plan.

use mdc_cleaner::{check, prepare, run, Log, Selection};
use mdc_rules::{classify, rule, Env, RuleSet, Verdict};
use mdc_scanner::{walk, Progress};
use std::io::{BufRead, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = clean(&args) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn ask(question: &str) -> String {
    print!("{question} ");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    let _ = std::io::stdin().lock().read_line(&mut s);
    s.trim().to_string()
}

fn clean(args: &[String]) -> Result<(), String> {
    let has = |f: &str| args.iter().any(|a| a == f);
    let id = args.iter().position(|a| a == "--rule").and_then(|i| args.get(i + 1));
    let (Some(folder), Some(id)) = (args.first().filter(|a| !a.starts_with("--")), id) else {
        return Err("usage: mdc-clean <folder> --rule <id> [--command] [--apply]".into());
    };
    let apply = has("--apply");
    let env = Env::system().ok_or("Windows did not report the known folders")?;
    let set = RuleSet::new(&env, rule::builtin(), Default::default())?;
    if !set.rules.iter().any(|r| &r.id == id) {
        return Err(format!("unknown rule {id}"));
    }
    let scan = walk::scan(Path::new(folder), &Progress::default()).map_err(|e| e.to_string())?;
    let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs();
    let now = (unix + 11_644_473_600) * 10_000_000;
    let hits = classify(&set, &scan.tree, now, &|p| std::fs::read_to_string(p).ok());

    let mut chosen = Vec::new();
    if !has("--command") {
        for h in hits.iter().filter(|h| &set.rules[h.rule as usize].id == id) {
            // The simulation shows them as if accepted.
            let yes = !apply || h.verdict == Verdict::Review && ask(&format!("review: {} - include it? [y/N]", scan.tree.path(h.node))) == "y";
            chosen.push(Selection { node: h.node, acknowledged: yes });
        }
    }
    let mut plan = prepare(&set, &scan.tree, &hits, &chosen);
    if has("--command") && !plan.add_command(&set, id, &std::env::var_os("PATH").unwrap_or_default()) {
        return Err(format!("rule {id} has no command, or its program is not installed"));
    }

    let mib = |n: u64| n as f64 / (1u64 << 20) as f64;
    for i in plan.items() {
        println!("recycle {:>10.1} MiB  {:?}  {}", mib(i.alloc), i.verdict, i.path);
        if !apply {
            if let Err(why) = check::check(set.guard(), &scan.tree, i.node()) {
                println!("        would be skipped: {why:?}");
            }
        }
    }
    for (path, why) in plan.refused() {
        println!("skip    {why:?}  {path}");
    }
    for c in plan.commands() {
        println!("run     {} {}\n        {} It does not use the Recycle Bin.", c.program.display(), c.args().join(" "), c.warning().1);
    }
    println!("total   {:.1} MiB. Space is freed when you empty the Recycle Bin.", mib(plan.items().iter().map(|i| i.alloc).sum()));
    if !apply || (plan.items().is_empty() && plan.commands().is_empty()) {
        return Ok(());
    }
    if ask("Type CLEAN to continue:") != "CLEAN" {
        return Err("not confirmed, nothing was changed".into());
    }
    let path = Log::default_path(&env).ok_or("no place for the action log")?;
    let mut log = Log::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let each = &mut |r: &mdc_cleaner::plan::Report| println!("{:?}  {}", r.outcome, r.what);
    run(plan.confirm(), set.guard(), &scan.tree, &mut log, &Default::default(), each)
}
