//! Churn from git history: for each file, how many commits touched it and how many lines
//! were added and deleted. Renames are followed, so a file's history before a rename is
//! counted under its current name.

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChurn {
    pub path: String,
    pub commits: u32,
    pub added: u64,
    pub deleted: u64,
}

impl FileChurn {
    pub fn lines(&self) -> u64 {
        self.added + self.deleted
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Churn {
    /// Commits in the range (merges excluded).
    pub commits: u32,
    /// Date of the oldest commit, `YYYY-MM-DD`.
    pub first: Option<String>,
    /// Date of the newest commit, `YYYY-MM-DD`.
    pub last: Option<String>,
    /// Most-changed first: by commits, then lines changed, then path.
    pub files: Vec<FileChurn>,
}

const MARKER: &str = "@@census ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinceError {
    /// git found nothing it could read as a date.
    Invalid,
    /// git isn't installed, so the value can't be checked (churn will be skipped anyway).
    NoGit,
}

/// Turns a `--since` value into seconds since the Unix epoch with git's own date parser.
///
/// `git log --since` accepts anything and silently ignores what it can't read, so the value is
/// checked with `git config --type=expiry-date`, which uses the same parser but reports when
/// nothing in the text is a date. The returned timestamp is what [`collect`] then filters on,
/// so the filter applied is exactly the one that was checked.
pub fn resolve_since(text: &str) -> Result<u64, SinceError> {
    let out = Command::new("git")
        .arg("-c")
        .arg(format!("census.since={text}"))
        .args(["config", "--type=expiry-date", "census.since"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|_| SinceError::NoGit)?;
    if !out.status.success() {
        return Err(SinceError::Invalid);
    }
    parse_expiry(&String::from_utf8_lossy(&out.stdout)).ok_or(SinceError::Invalid)
}

/// Reads `git config --type=expiry-date` output. git prints the largest u64 for "now".
fn parse_expiry(stdout: &str) -> Option<u64> {
    let ts: u64 = stdout.trim().parse().ok()?;
    if ts == u64::MAX {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?;
        return Some(now.as_secs());
    }
    Some(ts)
}

/// Reads churn for the files under `root`, optionally only commits made after `since`
/// (seconds since the Unix epoch, from [`resolve_since`]; 0 means all history).
pub fn collect(root: &Path, since: Option<u64>) -> Result<Churn, String> {
    let probe = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--is-inside-work-tree"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|_| "git is not installed".to_string())?;
    if !probe.status.success() || String::from_utf8_lossy(&probe.stdout).trim() != "true" {
        return Err("not a git repository".to_string());
    }

    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .args(["-c", "core.quotepath=off", "log", "--numstat", "-M", "--no-merges", "--relative"])
        .arg(format!("--format={MARKER}%as"))
        .env("GIT_TERMINAL_PROMPT", "0");
    if let Some(since) = since.filter(|&s| s > 0) {
        cmd.arg(format!("--since=@{since}"));
    }
    cmd.args(["--", "."]);
    let out = cmd.output().map_err(|e| format!("could not run git: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        if err.contains("does not have any commits") {
            return Ok(Churn::default());
        }
        return Err(format!("git log failed: {}", err.trim()));
    }
    Ok(parse_log(&String::from_utf8_lossy(&out.stdout)))
}

/// Parses `git log --numstat --format=@@census %as` output (newest commit first).
pub fn parse_log(text: &str) -> Churn {
    let mut churn = Churn::default();
    // Old path -> the name it has now. Built newest-first, so each rename is seen before
    // the older commits that used the old name.
    let mut renamed: HashMap<String, String> = HashMap::new();
    let mut files: HashMap<String, FileChurn> = HashMap::new();

    for line in text.lines() {
        if let Some(date) = line.strip_prefix(MARKER) {
            churn.commits += 1;
            let date = date.trim().to_string();
            if churn.last.is_none() {
                churn.last = Some(date.clone());
            }
            churn.first = Some(date);
            continue;
        }
        let mut parts = line.splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let (Some(added), Some(deleted)) = (count_field(a), count_field(d)) else {
            continue;
        };
        let (old, new) = split_rename(&unquote(path));
        let current = renamed.get(&new).cloned().unwrap_or(new);
        if let Some(old) = old {
            if old != current {
                renamed.insert(old, current.clone());
            }
        }
        let entry = files.entry(current.clone()).or_insert_with(|| FileChurn {
            path: current,
            commits: 0,
            added: 0,
            deleted: 0,
        });
        entry.commits += 1;
        entry.added += added;
        entry.deleted += deleted;
    }

    churn.files = files.into_values().collect();
    churn
        .files
        .sort_by(|a, b| b.commits.cmp(&a.commits).then(b.lines().cmp(&a.lines())).then(a.path.cmp(&b.path)));
    churn
}

/// A numstat count: a number, or `-` for a binary file (counted as 0 lines).
fn count_field(s: &str) -> Option<u64> {
    if s == "-" { Some(0) } else { s.parse().ok() }
}

/// Splits git's rename notation into (old path, new path):
/// `src/{a.rs => b.rs}`, `{old => new}/x.rs`, `lib/{ => sub}/x.rs`, `a.rs => b.rs`.
pub fn split_rename(p: &str) -> (Option<String>, String) {
    if let (Some(open), Some(close)) = (p.find('{'), p.rfind('}')) {
        if open < close {
            if let Some((left, right)) = p[open + 1..close].split_once(" => ") {
                let (pre, post) = (&p[..open], &p[close + 1..]);
                return (Some(tidy(format!("{pre}{left}{post}"))), tidy(format!("{pre}{right}{post}")));
            }
        }
    }
    match p.split_once(" => ") {
        Some((left, right)) => (Some(left.to_string()), right.to_string()),
        None => (None, p.to_string()),
    }
}

/// Removes the doubled or leading `/` left when one side of a rename is empty.
fn tidy(s: String) -> String {
    let mut s = s;
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    s.trim_start_matches('/').to_string()
}

/// Undoes git's C-style quoting of unusual paths: `"a \"b\".rs"` -> `a "b".rs`.
fn unquote(p: &str) -> String {
    let Some(inner) = p.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return p.to_string();
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_forms() {
        assert_eq!(split_rename("src/a.rs"), (None, "src/a.rs".into()));
        assert_eq!(split_rename("src/{a.rs => b.rs}"), (Some("src/a.rs".into()), "src/b.rs".into()));
        assert_eq!(split_rename("{old => new}/x.rs"), (Some("old/x.rs".into()), "new/x.rs".into()));
        assert_eq!(split_rename("lib/{ => sub}/x.rs"), (Some("lib/x.rs".into()), "lib/sub/x.rs".into()));
        assert_eq!(split_rename("{ => sub}/x.rs"), (Some("x.rs".into()), "sub/x.rs".into()));
        assert_eq!(split_rename("a.rs => b.rs"), (Some("a.rs".into()), "b.rs".into()));
        assert_eq!(split_rename("{weird}.js"), (None, "{weird}.js".into()));
    }

    #[test]
    fn quoted_paths() {
        assert_eq!(unquote("\"a \\\"b\\\".rs\""), "a \"b\".rs");
        assert_eq!(unquote("plain.rs"), "plain.rs");
    }

    #[test]
    fn parses_numstat_and_follows_renames() {
        // Newest first, as git prints it.
        let log = "\
@@census 2026-11-30

4\t1\tsrc/engine.rs
-\t-\tassets/logo.png

@@census 2026-11-20

2\t2\tsrc/{core.rs => engine.rs}
1\t0\tREADME.md

@@census 2026-11-10

10\t0\tsrc/core.rs
3\t0\tREADME.md
";
        let churn = parse_log(log);
        assert_eq!(churn.commits, 3);
        assert_eq!(churn.first.as_deref(), Some("2026-11-10"));
        assert_eq!(churn.last.as_deref(), Some("2026-11-30"));
        assert_eq!(
            churn.files,
            vec![
                FileChurn { path: "src/engine.rs".into(), commits: 3, added: 16, deleted: 3 },
                FileChurn { path: "README.md".into(), commits: 2, added: 4, deleted: 0 },
                FileChurn { path: "assets/logo.png".into(), commits: 1, added: 0, deleted: 0 },
            ]
        );
    }

    #[test]
    fn chained_renames_end_at_the_current_name() {
        let log = "\
@@census 2026-03-01
0\t0\t{b => c}.rs
@@census 2026-02-01
0\t0\t{a => b}.rs
@@census 2026-01-01
5\t0\ta.rs
";
        let churn = parse_log(log);
        assert_eq!(churn.files.len(), 1);
        assert_eq!(churn.files[0].path, "c.rs");
        assert_eq!(churn.files[0].commits, 3);
        assert_eq!(churn.files[0].added, 5);
    }

    #[test]
    fn a_reused_name_keeps_separate_history() {
        // a.rs was renamed to b.rs, then a new a.rs was created.
        let log = "\
@@census 2026-03-01
7\t0\ta.rs
@@census 2026-02-01
0\t0\ta.rs => b.rs
@@census 2026-01-01
5\t0\ta.rs
";
        let churn = parse_log(log);
        let get = |p: &str| churn.files.iter().find(|f| f.path == p).unwrap().clone();
        assert_eq!(get("a.rs").commits, 1);
        assert_eq!(get("a.rs").added, 7);
        assert_eq!(get("b.rs").commits, 2);
        assert_eq!(get("b.rs").added, 5);
    }

    #[test]
    fn expiry_output() {
        assert_eq!(parse_expiry("1790835173\n"), Some(1_790_835_173));
        assert_eq!(parse_expiry("0\n"), Some(0));
        assert_eq!(parse_expiry(""), None);
        assert_eq!(parse_expiry("soon"), None);
        // "now" comes back as u64::MAX; it becomes the current time.
        let now = parse_expiry("18446744073709551615").unwrap();
        assert!(now > 1_700_000_000 && now < u64::MAX);
    }

    #[test]
    fn git_rejects_nonsense_dates() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        assert_eq!(resolve_since("garbage words"), Err(SinceError::Invalid));
        assert_eq!(resolve_since(""), Err(SinceError::Invalid));
        assert!(resolve_since("6 months ago").is_ok());
        assert!(resolve_since("2026-01-01").is_ok());
        assert_eq!(resolve_since("never"), Ok(0));
    }

    #[test]
    fn empty_log() {
        assert_eq!(parse_log(""), Churn::default());
    }
}
