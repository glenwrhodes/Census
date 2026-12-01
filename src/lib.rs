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
    /// Only count churn from commits newer than this.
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
    /// Full path of the scanned folder.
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
    pub since: Option<String>,
}

/// Scans the folder: walks and counts files while reading git history on another thread.
pub fn run(opts: &Options) -> anyhow::Result<Report> {
    let meta =
        std::fs::metadata(&opts.root).with_context(|| format!("can't open {}", opts.root.display()))?;
    if !meta.is_dir() {
        bail!("{} is not a folder", opts.root.display());
    }
    let start = Instant::now();

    let (walked, churn) = std::thread::scope(|s| {
        let history = opts.churn.then(|| s.spawn(|| churn::collect(&opts.root, opts.since.as_deref())));
        let walked = walk::walk(&opts.root, opts.threads);
        let churn = match history.map(|h| h.join()) {
            None => ChurnStatus::Disabled,
            Some(Ok(Ok(c))) => ChurnStatus::Ready(c),
            Some(Ok(Err(reason))) => ChurnStatus::Unavailable(reason),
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
        since: opts.since.clone(),
    })
}

/// The absolute path without Windows' `\\?\` prefix, with the home folder shown as `~`
/// so the user name doesn't appear in output that may be shared or recorded.
fn display_path(p: &Path) -> String {
    let path = absolute(p);
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|h| !h.is_empty())
        .map(|h| absolute(Path::new(&h)));
    match home {
        Some(home) => shorten_home(&path, &home),
        None => path,
    }
}

fn absolute(p: &Path) -> String {
    let full = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = full.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

/// `C:\Users\me\code\x` with home `C:\Users\me` -> `~\code\x`. Only whole folder names match.
pub fn shorten_home(path: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return path.to_string();
    }
    match path.strip_prefix(home) {
        Some("") => "~".to_string(),
        Some(rest) if rest.starts_with(['/', '\\']) => format!("~{rest}"),
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::shorten_home;

    #[test]
    fn home_folder_becomes_tilde() {
        assert_eq!(shorten_home(r"C:\Users\me\code\x", r"C:\Users\me"), r"~\code\x");
        assert_eq!(shorten_home("/home/me/src", "/home/me/"), "~/src");
        assert_eq!(shorten_home("/home/me", "/home/me"), "~");
    }

    #[test]
    fn other_paths_are_unchanged() {
        assert_eq!(shorten_home("/home/meadow/src", "/home/me"), "/home/meadow/src");
        assert_eq!(shorten_home("/srv/app", "/home/me"), "/srv/app");
        assert_eq!(shorten_home("/srv/app", ""), "/srv/app");
    }
}
