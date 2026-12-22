# Multi Disk Cleaner

Windows disk analyzer with rules and, later, AI explanations. Rust workspace, GPL-3.0. The interface will use Tauri 2 with React and TypeScript.

- `crates/scanner` reads the disk, `crates/rules` classifies and never deletes, `crates/cleaner` is the only crate that deletes.
- Safety order: protected paths > rules > AI. The AI can never mark an item as safe or run anything.
- Windows permanently deletes, without notice, what does not fit in the Recycle Bin. Never remove the capacity check in `crates/cleaner/src/bin.rs`.
- Tests that delete files work only inside a temporary folder they create.
- Checks: `cargo test` and `cargo clippy --all-targets`.
