# Multi Disk Cleaner

Windows disk analyzer with rules and AI explanations. Tauri 2 (Rust + React/TypeScript), GPL-3.0.

- Active plan, decisions and log: [PLAN-multi-disk-cleaner.md](PLAN-multi-disk-cleaner.md). Add a dated log line after each finished step.
- Safety order: protected paths > rules > AI. The AI can never mark an item as safe or run anything.
- Tests that delete files work only inside a temporary folder they create.
