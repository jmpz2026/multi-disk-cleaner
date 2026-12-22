# Multi Disk Cleaner

Windows disk analyzer with rules and AI explanations. Rust workspace, GPL-3.0, with a Tauri 2 interface in React and TypeScript.

- `crates/scanner` reads the disk, `crates/rules` classifies and never deletes, `crates/cleaner` is the only crate that deletes.
- `crates/session` answers the interface about one scan (paging, treemap, two-step cleaning) and has no window code. `src-tauri` only exposes it, and `ui` draws it.
- `crates/ai` asks the providers and checks their answers, `crates/store` keeps settings, the AI cache, past scans and API keys. `src-tauri/src/ai.rs` joins them.
- The history keeps the last 20 scans of each drive (path plus volume serial), only with folders of 50 MiB or more. `crates/session/src/changes.rs` lists a change only in the folder that caused it, not in every folder above.
- `crates/dupes` finds identical files of 1 MiB or more and never deletes. A duplicate moves only if `hold_copy` in `crates/cleaner/src/plan.rs` has just read another identical copy that stays, and keeps it locked meanwhile.
- API keys and the privacy consent belong to a server address, not to a provider name. No key ever goes back to the interface, and AI errors carry no server text.
- The chat (`crates/ai/src/chat.rs`) only has read-only tools, answered by `crates/session/src/chat.rs`. It can propose only what the app already offers, and the user marks it. It has its own consent, and the conversation is never saved.
- Change `VERSION` in `crates/ai/src/prompt.rs` when the prompt or its schema changes, or old cached answers stay. Prices in `price.rs` are a dated snapshot.
- The interface sends scan, item and rule numbers or names, never paths to delete nor command lines. A cleanup needs the one-use token of the list the user saw.
- The window has no Tauri capabilities and a strict CSP. Keep both.
- Safety order: protected paths > rules > AI. The AI can never mark an item as safe or run anything.
- Windows permanently deletes, without notice, what does not fit in the Recycle Bin. Never remove the capacity check in `crates/cleaner/src/bin.rs`.
- Tests that delete files work only inside a temporary folder they create.
- Every text exists in Spanish and English in `ui/src/i18n.ts`. A new `Reason` or `Error` in Rust needs its text there; a test checks it.
- Checks: `cargo test --workspace`, `cargo clippy --workspace --all-targets`, and in `ui`: `npx tsc --noEmit`, `npx vitest run`. `ui/dist` must exist to compile `src-tauri`: run `npm run build` in `ui` first.
- Real window: `python scripts/e2e.py`. It cleans and restores a folder it creates, and uses a fake AI provider. `MDC_SCAN_ROOT` and `MDC_DATA_DIR` only work in debug builds.
- Installer: `python scripts/notices.py`, then `ui/node_modules/.bin/tauri build --config src-tauri/tauri.installer.conf.json`. The extra config is separate because its files do not exist in a plain build. `python scripts/installer_check.py` installs, opens and uninstalls it, and scans C: (about 2 minutes).
- A `v*` tag equal to the version in `Cargo.toml` builds a draft release. `ui/package.json` has the same version. Publishing is manual.
