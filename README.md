# Census

[![Build and release](https://github.com/glenwrhodes/Census/actions/workflows/build.yml/badge.svg)](https://github.com/glenwrhodes/Census/actions/workflows/build.yml)

Repository stats from the command line: lines by language, largest files, and churn,
shown as terminal tables plus an optional self-contained HTML report with charts.

## Download (Windows)

**[Download the latest release](https://github.com/glenwrhodes/Census/releases/latest)**, or the zip directly:
[census-windows-x64.zip](https://github.com/glenwrhodes/Census/releases/latest/download/census-windows-x64.zip).
No GitHub account is needed, and nothing needs installing: the zip holds `census.exe` and this README.
Every push to `main` is built, tested and published as a new release, so the link above always
serves the newest build.

`census.exe` isn't code-signed, so Windows may warn about it. If it does, choose
**More info → Run anyway**.

On Linux or macOS, build it from source (see [Build and test](#build-and-test)).

## Run it

Census is a command-line program, so run it from a terminal (PowerShell, Windows Terminal or
Command Prompt). Double-clicking `census.exe` only flashes a window that closes straight away.

1. Unzip `census-windows-x64.zip`, for example into `C:\Tools\Census`.
2. Open a terminal in that folder (on Windows 11, right-click the folder in Explorer →
   **Open in Terminal**; or `cd C:\Tools\Census` in any terminal).
3. Point it at a folder, usually a git repository:

```
.\census.exe C:\path\to\your\repo
.\census.exe C:\path\to\your\repo --html report.html
.\census.exe C:\path\to\your\repo --since "6 months ago" --top 20
```

| Option | What it does |
| --- | --- |
| `PATH` | Folder to scan (default: the current folder) |
| `--html FILE` | Also write a self-contained HTML report with charts |
| `--top N` | Rows in the largest-files and churn tables (default 10) |
| `--since WHEN` | Only count churn from commits after a date: `2026-01-01`, `"6 months ago"`, `yesterday` |
| `--no-churn` | Don't read git history |
| `--threads N` | Threads for the file walk (default: one per CPU) |
| `--color WHEN` | `auto` (default), `always` or `never`; see below |
| `--no-color` | Same as `--color never` |
| `--version` | Show the version |

**Colour:** `--color auto` colours the output only when it goes to a terminal, and not when the
`NO_COLOR` environment variable is set or `TERM=dumb`. `--color always` writes colour codes
even when the output is piped or redirected, for capturing it, e.g.
`.\census.exe C:\path\to\repo --color always > census.ansi`; it also wins over `NO_COLOR`.
`--color never` and `--no-color` turn colour off.

## What it shows

- **Languages**: files, code, comment and blank lines per language, about 40 languages.
- **Largest files**: by line count, with size on disk.
- **Churn**: commits and lines added/deleted per file from `git log`, following renames.
  Needs `git` on the PATH and a git repository; otherwise the section is skipped with a note.
  `--since` takes any date git understands. Text git can't read as a date is rejected with an
  error instead of being silently ignored, and the output shows the date the filter resolved to.
- **HTML report**: one file with no external scripts, fonts or images. It has light and dark
  themes, hover tooltips, and a table view of every chart.
- **Privacy**: paths under your home folder are shown as `~` in the terminal, the HTML report and
  error messages, so the output can be shared or recorded without your user name.

## How lines are counted

- A line with only whitespace is **blank**, even inside a comment or string.
- A line with any code on it is **code**, even if it also has a trailing comment.
- A line with only comment text is a **comment**; doc comments count as comments.
- Comment markers inside string literals are ignored, and nested block comments are
  handled for languages that have them (Rust, Swift, Kotlin, Haskell, ...).
- Python docstrings count as code (they are strings).

The walk respects `.gitignore` even outside a git repo and skips hidden files and folders.
Binary files (a NUL byte in the first 8 KiB) and files of unknown languages are skipped and counted
in a note at the end.

### Known limitations

- Raw strings (`r#"..."#`, C++ `R"(...)"`), heredocs and regex literals get only basic handling.
- Ruby `=begin`/`=end` blocks and Lua long-bracket levels (`--[==[`) aren't recognised.

## Build and test

Needs Rust 1.85 or newer (CI uses 1.95.0).

```
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
```

On Windows the release exe links the C runtime statically (`.cargo/config.toml`), so it runs
without the Visual C++ Redistributable. To check a packed zip the way CI does:

```
./scripts/package.ps1 -Exe target/release/census.exe -OutDir dist
./scripts/smoke-test.ps1 -Zip dist/census-windows-x64.zip
```

© 2026 Tiny Moosh Games Inc.
