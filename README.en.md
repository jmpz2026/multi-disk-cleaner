<p align="center">
  <img src="docs/img/banner.png" alt="Multi Disk Cleaner: a disk map where each block shows whether it is safe to delete, needs a review or must not be touched" width="100%" />
</p>

<p align="center">
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20and%2011-14704F?style=for-the-badge&labelColor=12303F" />
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-F0B429?style=for-the-badge&logo=rust&logoColor=white&labelColor=12303F" />
  <a href="LICENSE"><img alt="GPL-3.0 license" src="https://img.shields.io/badge/license-GPL--3.0-14704F?style=for-the-badge&labelColor=12303F" /></a>
  <img alt="Status: in development" src="https://img.shields.io/badge/status-in%20development-A32E4A?style=for-the-badge&labelColor=12303F" />
</p>

<p align="center"><a href="README.md">Español</a> · <b>English</b></p>

Other programs show you what takes up space. **Multi Disk Cleaner also tells you what you can delete**, what happens if you do, and how to get it back.

> [!NOTE]
> The project is in development. It already scans, classifies and cleans, from a window or from the terminal. The window also finds duplicates, shows what changed between scans and can use AI to explain what no rule knows.

## How it works

```mermaid
flowchart LR
    A[Scan the disk] --> B[Classify with rules]
    B --> C[You choose and confirm]
    C --> D[Check that nothing changed]
    D --> E[Move to the Recycle Bin]
```

Each known folder gets one of these answers:

| | What it means | Example |
|---|---|---|
| 🟢 **Safe** | It is created or downloaded again | The npm cache, or `node_modules` with its lockfile |
| 🟡 **Review** | Probably not needed, but you decide | Ollama models, Python environments |
| 🔴 **Keep** | You would lose something for good | The Docker disk, Maven jars installed by hand |

What no rule recognizes stays unclassified. You can ask an AI to explain it.

## See it in action

**1. Ask what can be deleted.** This command only reads.

<p align="center"><img src="docs/img/reglas.png" alt="Output of mdc-rules: 0.83 GiB safe, 0.06 GiB to review" width="850" /></p>

**2. See what the cleanup would do.** Without `--apply` it is a simulation.

<p align="center"><img src="docs/img/simulacion.png" alt="Output of mdc-clean: it would move node_modules to the Recycle Bin, 314 MiB" width="850" /></p>

<p align="center"><sub>Real output on a test folder, without the first line of statistics.</sub></p>

## Download

Get `multi-disk-cleaner_<version>_x64-setup.exe` from [Releases](https://github.com/jmpz2026/multi-disk-cleaner/releases). It installs only for your user and does not ask for administrator permission.

**Windows will show a SmartScreen warning**, because the installer has no Windows certificate. Before you open it, check that it is ours. This command must give the same value as `SHA256SUMS.txt`, on the same page:

```powershell
Get-FileHash .\multi-disk-cleaner_*_x64-setup.exe
```

If it matches, choose **More info** and then **Run anyway**.

Uninstalling keeps your settings, the history and the action log, unless you check the box to delete the data. AI keys stay in Windows Credential Manager: delete them from the program first, or from there later.

### Updates

From version 0.2.0 on, the program checks GitHub for a new version when it opens, and tells you. It sends nothing about your drives. You can turn this off in **Updates**, the button with the arrow pointing down, and check only when you want.

Nothing is downloaded until you press **Update and restart**. Before installing, it checks that the file has our signature and is the announced version. It does not update during a scan, a cleanup, a search or an AI answer.

Version 0.1.0 cannot update itself: install the next one by hand.

## Build it

You need Windows 10 or 11 and [Rust](https://rustup.rs) with the C++ build tools. For the window, also [Node.js](https://nodejs.org) 22 or later.

### With a window

```powershell
git clone https://github.com/jmpz2026/multi-disk-cleaner.git
cd multi-disk-cleaner
npm ci --prefix ui
npm run build --prefix ui
cargo build --release -p multi-disk-cleaner --features custom-protocol
.\target\release\multi-disk-cleaner
```

### From the terminal

```powershell
git clone https://github.com/jmpz2026/multi-disk-cleaner.git
cd multi-disk-cleaner
cargo build --release
cd target\release
```

| I want to... | Command |
|---|---|
| See what takes up space | `.\mdc-scan "C:\MyProjects"` |
| Scan a whole NTFS drive faster (asks for administrator permission) | `.\mdc-scan C --fast` |
| See what can be deleted | `.\mdc-rules "C:\MyProjects"` |
| Simulate a cleanup | `.\mdc-clean "C:\MyProjects" --rule node-modules-locked` |
| Clean for real | The same command with `--apply` |

After `--rule` goes the name of one of our own rules, as `mdc-rules` shows them. They are all in [`rules/`](rules); the Winapp2 ones cannot be cleaned from here yet.

## What it does to avoid breaking things

- **Everything goes to the Recycle Bin.** Moving files there does not free space until you empty it, and only you do that.
- **If it does not fit in the Recycle Bin, it is left alone.** In our tests, Windows permanently deleted what did not fit, without notice.
- **It checks again right before moving.** If a file changed since the scan, or the folder is now a link to somewhere else, it skips it and tells you why.
- **No rule can touch some folders:** Windows, installed programs, your keys and other users' folders. Documents, Desktop and similar folders are never deleted whole.
- **It records every action** in `%LocalAppData%\MultiDiskCleaner\actions.jsonl`. If it cannot write there, it does not delete.

The exception is official commands, such as `pip cache purge`, requested with `--command`. They do not use the Recycle Bin, and the program warns you before running them.

## Changes and duplicates

Both are in the window.

- **Changes** compares the scan with an earlier one of the same drive: what grew, what shrank, what is new and what is gone. The last 20 scans of each drive are kept on your computer, only with folders of 50 MiB or more. You can clear the history at any time.
- **Duplicates** finds identical files of 1 MiB or more by comparing their full content, and only when you ask. You choose which copies to move to the Recycle Bin. At least one always stays, and it is read again right before the others move.

## AI explanations and chat

They are optional and only work from the window. You choose the provider: Claude, DeepSeek, OpenAI, OpenRouter, Ollama, LM Studio or another one compatible with OpenAI. With Ollama or LM Studio on your computer, the program does not send the data anywhere else.

- **You decide when.** Before anything is sent for an analysis, you see how many folders there are, which server they go to and an approximate cost, if we know the price of the model.
- **What the analysis sends:** real paths, names, sizes and dates of folders of 100 MiB or more that no rule knows.
- **What the chat can send:** the same kind of data, but from anywhere on the scanned drive, plus the folders that changed since earlier scans. That is why it asks for its own consent, unless the model is local. The conversation is not saved.
- **Paths can include your user name.** File content is never sent.
- **The AI only explains and proposes.** It never marks anything as safe and never deletes. You mark what you want to clean, and it goes through the same checks as always.
- **You do not pay twice** for analyzing a folder that has not changed: the answer is kept on your computer.
- **Your key** stays in Windows Credential Manager.

Tested with DeepSeek. With the other providers, only with simulated servers.

## Status

- [x] Scanner: fast mode (reads the NTFS file table) and normal mode
- [x] Our own rules and protected paths, plus part of Winapp2
- [x] Cleanup with Recycle Bin, official commands and a log
- [x] Window with tree, disk map and recommendations, in Spanish and English
- [x] AI explanations for the unknown, with the provider you choose
- [x] History, chat and duplicate files
- [x] Installer, without a Windows certificate
- [x] Signed updates

## License

Code under [GPL-3.0](LICENSE). The rules in `rules/winapp2` belong to the [Winapp2](https://github.com/MoscaDotTo/Winapp2) project, under CC BY-SA 4.0. Details in [ATTRIBUTION.md](rules/winapp2/ATTRIBUTION.md). The installer includes the licenses of the libraries it uses, in `THIRD-PARTY-NOTICES.txt`.
