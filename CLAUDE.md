# Multi Disk Cleaner

Windows disk analyzer with rules and, later, AI explanations. Rust workspace, GPL-3.0, with a Tauri 2 interface in React and TypeScript.

- `crates/scanner` reads the disk, `crates/rules` classifies and never deletes, `crates/cleaner` is the only crate that deletes.
- `crates/session` answers the interface about one scan (paging, treemap, two-step cleaning) and has no window code. `src-tauri` only exposes it, and `ui` draws it.
- The interface sends scan, item and rule numbers or names, never paths to delete nor command lines. A cleanup needs the one-use token of the list the user saw.
- The window has no Tauri capabilities and a strict CSP. Keep both.
- Safety order: protected paths > rules > AI. The AI can never mark an item as safe or run anything.
- Windows permanently deletes, without notice, what does not fit in the Recycle Bin. Never remove the capacity check in `crates/cleaner/src/bin.rs`.
- Tests that delete files work only inside a temporary folder they create.
- Every text exists in Spanish and English in `ui/src/i18n.ts`. A new `Reason` or `Error` in Rust needs its text there; a test checks it.
- Checks: `cargo test --workspace`, `cargo clippy --workspace --all-targets`, and in `ui`: `npx tsc --noEmit`, `npx vitest run`. `ui/dist` must exist to compile `src-tauri`: run `npm run build` in `ui` first.
- Real window: `python scripts/e2e.py`. It cleans and restores a folder it creates.
