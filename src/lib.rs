//! Census: repository stats - lines by language, largest files, churn.

pub mod churn;
pub mod count;
pub mod html;
pub mod lang;
pub mod palette;
pub mod stats;
pub mod term;
pub mod text;
pub mod walk;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};

pub const COPYRIGHT: &str = "© 2026 Tiny Moosh Games Inc.";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct Options {
    pub root: PathBuf,
    /// Rows in the largest-files and churn tables.
    pub top: usize,
    /// Only count churn from commits after this (any date git understands; checked before use).
    pub since: Option<String>,
    pub churn: bool,
    /// Walk threads (0 = one per CPU).
    pub threads: usize,
}

#[derive(Debug, Clone)]
pub enum ChurnStatus {
    Ready(churn::Churn),
    /// Churn was wanted but isn't available; the reason is shown to the user.
    Unavailable(String),
    Disabled,
}

#[derive(Debug, Clone)]
pub struct Report {
    /// Path of the scanned folder, with the home folder shown as `~`.
    pub root: String,
    /// The folder's own name.
    pub root_name: String,
    pub summary: stats::Summary,
    pub largest: Vec<walk::FileStat>,
    /// Churn with `files` cut to the top rows and limited to files that still exist.
    pub churn: ChurnStatus,
    /// How many existing files had any churn, before cutting to the top rows.
    pub churned_files: usize,
    pub skipped: u64,
    pub errors: Vec<String>,
    pub elapsed: Duration,
    /// The churn date filter as shown to the user, e.g. `6 months ago (2026-06-01)`.
    pub since: Option<String>,
}

/// Scans the folder: walks and counts files while reading git history on another thread.
pub fn run(opts: &Options) -> anyhow::Result<Report> {
    let meta =
        std::fs::metadata(&opts.root).with_context(|| format!("can't open {}", display_path(&opts.root)))?;
    if !meta.is_dir() {
        bail!("{} is not a folder", display_path(&opts.root));
    }

    // Check --since before doing any work, so a typo fails fast instead of being ignored.
    let mut since_ts = None;
    let mut since_label = None;
    if let (Some(text), true) = (&opts.since, opts.churn) {
        match churn::resolve_since(text) {
            Ok(ts) => {
                since_ts = Some(ts);
                since_label = Some(since_label_for(text, ts));
            }
            Err(churn::SinceError::Invalid) => bail!(
                "--since \"{text}\" isn't a date git understands; try a date like \"2026-01-01\" \
                 or a phrase like \"6 months ago\""
            ),
            // No git: churn is reported as unavailable, so there is nothing to filter.
            Err(churn::SinceError::NoGit) => {}
        }
    }

    let start = Instant::now();
    let (walked, churn) = std::thread::scope(|s| {
        let history = opts.churn.then(|| s.spawn(|| churn::collect(&opts.root, since_ts)));
        let walked = walk::walk(&opts.root, opts.threads);
        let churn = match history.map(|h| h.join()) {
            None => ChurnStatus::Disabled,
            Some(Ok(Ok(c))) => ChurnStatus::Ready(c),
            Some(Ok(Err(reason))) => ChurnStatus::Unavailable(hide_home(&reason)),
            Some(Err(_)) => ChurnStatus::Unavailable("reading git history failed".to_string()),
        };
        (walked, churn)
    });

    let mut churned_files = 0;
    let churn = match churn {
        ChurnStatus::Ready(mut c) => {
            c.files.retain(|f| opts.root.join(&f.path).is_file());
            churned_files = c.files.len();
            c.files.truncate(opts.top);
            ChurnStatus::Ready(c)
        }
        other => other,
    };

    let summary = stats::summarize(&walked.files);
    let largest = stats::largest(&walked.files, opts.top);
    let root = display_path(&opts.root);
    let root_name = Path::new(&absolute(&opts.root))
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.clone());

    Ok(Report {
        root,
        root_name,
        summary,
        largest,
        churn,
        churned_files,
        skipped: walked.skipped,
        errors: walked.errors,
        elapsed: start.elapsed(),
        since: since_label,
    })
}

/// How a `--since` filter is described in the output: the user's words plus the date they
/// resolved to, e.g. `6 months ago (2026-06-01)`. A plain date is shown as typed.
pub fn since_label_for(text: &str, ts: u64) -> String {
    let text = text.trim();
    if ts == 0 {
        format!("{text} (all history)")
    } else if text::is_iso_date(text) {
        text.to_string()
    } else {
        format!("{text} ({})", text::utc_date(ts))
    }
}

/// A path for showing to the user: absolute when it exists (without Windows' `\\?\` prefix),
/// as given when it doesn't, and with the home folder shown as `~` so the user name never
/// appears in output that may be shared or recorded.
pub fn display_path(p: &Path) -> String {
    hide_home(&absolute(p))
}

/// Replaces the user's home folder with `~` anywhere in `text`, including paths inside
/// messages from git or the OS.
pub fn hide_home(text: &str) -> String {
    match home_dir() {
        Some(home) => replace_home(text, &home, cfg!(windows)),
        None => text.to_string(),
    }
}

fn home_dir() -> Option<String> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).filter(|h| !h.is_empty()).map(|h| absolute(Path::new(&h)))
}

fn absolute(p: &Path) -> String {
    let full = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = full.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

/// Replaces every whole-folder occurrence of `home` in `text` with `~`, written with either
/// slash style (git prints `C:/Users/me`). `ignore_case` is for Windows paths.
pub fn replace_home(text: &str, home: &str, ignore_case: bool) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return text.to_string();
    }
    let fold = |s: &str| {
        let s = s.replace('\\', "/");
        if ignore_case { s.to_ascii_lowercase() } else { s }
    };
    // Both foldings keep byte offsets, so matches in `hay` line up with `text`.
    let hay = fold(text);
    let needle = fold(home);
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    while let Some(found) = hay[pos..].find(&needle) {
        let start = pos + found;
        let end = start + needle.len();
        out.push_str(&text[pos..start]);
        if ends_folder(&text[end..]) {
            out.push('~');
        } else {
            out.push_str(&text[start..end]);
        }
        pos = end;
    }
    out.push_str(&text[pos..]);
    out
}

/// True when a match is followed by something that can't continue a folder name.
fn ends_folder(rest: &str) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        None | Some('/' | '\\') => true,
        // A full stop ends the folder only at the end of a sentence.
        Some('.') => chars.next().is_none_or(char::is_whitespace),
        Some(c) => !(c.is_alphanumeric() || c == '_' || c == '-'),
    }
}

#[cfg(test)]
mod tests {
    use super::{replace_home, since_label_for};

    #[test]
    fn home_folder_becomes_tilde() {
        assert_eq!(replace_home(r"C:\Users\me\code\x", r"C:\Users\me", true), r"~\code\x");
        assert_eq!(replace_home("/home/me/src", "/home/me/", false), "~/src");
        assert_eq!(replace_home("/home/me", "/home/me", false), "~");
    }

    #[test]
    fn home_inside_messages() {
        assert_eq!(
            replace_home(r"can't write C:\Users\me\out.html: denied", r"C:\Users\me", true),
            r"can't write ~\out.html: denied"
        );
        // git writes Windows paths with forward slashes; Windows paths ignore case.
        assert_eq!(
            replace_home("fatal: 'c:/users/ME/repo' is bad", r"C:\Users\me", true),
            "fatal: '~/repo' is bad"
        );
        assert_eq!(replace_home("in /home/me.", "/home/me", false), "in ~.");
        assert_eq!(replace_home("/home/me and /home/me/x", "/home/me", false), "~ and ~/x");
    }

    #[test]
    fn other_paths_are_unchanged() {
        assert_eq!(replace_home("/home/meadow/src", "/home/me", false), "/home/meadow/src");
        assert_eq!(replace_home("/home/me.old/x", "/home/me", false), "/home/me.old/x");
        assert_eq!(replace_home("/HOME/ME/x", "/home/me", false), "/HOME/ME/x");
        assert_eq!(replace_home("/srv/app", "/home/me", false), "/srv/app");
        assert_eq!(replace_home("/srv/app", "", false), "/srv/app");
    }

    #[test]
    fn since_labels() {
        assert_eq!(since_label_for("2026-01-01", 1_767_225_600), "2026-01-01");
        assert_eq!(since_label_for("6 months ago", 1_709_210_040), "6 months ago (2024-02-29)");
        assert_eq!(since_label_for("never", 0), "never (all history)");
    }
}
