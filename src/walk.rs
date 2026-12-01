//! Parallel file walk. Respects `.gitignore` (even outside a git repo), skips hidden files,
//! and counts each file on the worker thread that found it.

use std::fs;
use std::path::Path;
use std::sync::mpsc;

use ignore::{WalkBuilder, WalkState};

use crate::count::{self, LineCounts};
use crate::lang::{self, Language};

#[derive(Debug, Clone)]
pub struct FileStat {
    /// Path relative to the scan root, with `/` separators.
    pub path: String,
    pub language: &'static Language,
    pub counts: LineCounts,
    pub bytes: u64,
}

#[derive(Debug, Default)]
pub struct WalkOutcome {
    /// Counted files, sorted by path.
    pub files: Vec<FileStat>,
    /// Files skipped because the language is unknown or the file is binary.
    pub skipped: u64,
    /// Files or folders that couldn't be read.
    pub errors: Vec<String>,
}

enum Msg {
    File(FileStat),
    Skipped,
    Error(String),
}

/// Walks `root` with `threads` workers (0 = one per CPU).
pub fn walk(root: &Path, threads: usize) -> WalkOutcome {
    let (tx, rx) = mpsc::channel();
    WalkBuilder::new(root)
        .hidden(true)
        .require_git(false)
        .follow_links(false)
        .threads(threads)
        .build_parallel()
        .run(|| {
            let tx = tx.clone();
            Box::new(move |entry| {
                let msg = match entry {
                    Err(e) => Some(Msg::Error(e.to_string())),
                    Ok(entry) if entry.file_type().is_some_and(|t| t.is_file()) => {
                        Some(scan_file(root, entry.path()))
                    }
                    Ok(_) => None,
                };
                if let Some(msg) = msg {
                    let _ = tx.send(msg);
                }
                WalkState::Continue
            })
        });
    drop(tx);

    let mut out = WalkOutcome::default();
    for msg in rx {
        match msg {
            Msg::File(f) => out.files.push(f),
            Msg::Skipped => out.skipped += 1,
            Msg::Error(e) => out.errors.push(e),
        }
    }
    out.files.sort_by(|a, b| a.path.cmp(&b.path));
    out.errors.sort();
    out
}

fn scan_file(root: &Path, path: &Path) -> Msg {
    let Some(language) = lang::detect(path) else {
        return Msg::Skipped;
    };
    let data = match fs::read(path) {
        Ok(d) => d,
        Err(e) => return Msg::Error(format!("{}: {e}", path.display())),
    };
    if is_binary(&data) {
        return Msg::Skipped;
    }
    Msg::File(FileStat {
        path: relative(root, path),
        language,
        counts: count::count(&data, language),
        bytes: data.len() as u64,
    })
}

/// A NUL byte in the first 8 KiB means the file is binary.
pub fn is_binary(data: &[u8]) -> bool {
    data[..data.len().min(8192)].contains(&0)
}

/// `path` relative to `root`, joined with `/` on every platform.
pub fn relative(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let rel = if rel.as_os_str().is_empty() { Path::new(path.file_name().unwrap_or_default()) } else { rel };
    rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_detection() {
        assert!(is_binary(b"abc\0def"));
        assert!(!is_binary(b"plain text"));
        assert!(!is_binary(b""));
    }

    #[test]
    fn relative_paths_use_forward_slashes() {
        let root = Path::new("repo");
        assert_eq!(relative(root, &Path::new("repo").join("src").join("main.rs")), "src/main.rs");
        assert_eq!(relative(Path::new("."), Path::new("./src/lib.rs")), "src/lib.rs");
    }
}
