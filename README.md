# Census

Repository stats from the command line: lines by language, largest files, and churn,
shown as terminal tables plus an optional self-contained HTML report with charts.

```
census [PATH] [--html report.html] [--top 10] [--since WHEN] [--no-churn] [--threads N] [--color auto|always|never]
```

- **Languages**: files, code, comment and blank lines per language, about 40 languages.
- **Largest files**: by line count, with size on disk.
- **Churn**: commits and lines added/deleted per file from `git log`, following renames.
  Needs `git` on the PATH and a git repository; otherwise the section is skipped with a note.
  `--since` takes any date git understands (`2026-01-01`, `"6 months ago"`, `yesterday`).
  Text git can't read as a date is rejected with an error instead of being silently ignored,
  and the output shows the date the filter resolved to.
- **HTML report**: one file with no external scripts, fonts or images. It has light and dark
  themes, hover tooltips, and a table view of every chart.
- **Colour**: `--color auto` (the default) colours only a terminal, and not when `NO_COLOR` is set
  or `TERM=dumb`. `--color always` writes colour codes even when output is piped or redirected,
  for capturing it, e.g. `census . --color always > census.ansi`. `--color never` and `--no-color`
  turn colour off.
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

```
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
```

© 2026 Tiny Moosh Games Inc.
