use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Parser;

use census::{COPYRIGHT, Options, html, term, text};

const LONG_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\nCopyright © 2026 Tiny Moosh Games Inc.");

/// Repository stats: lines by language, largest files, churn.
#[derive(Parser, Debug)]
#[command(name = "census", version, long_version = LONG_VERSION, after_help = COPYRIGHT)]
struct Cli {
    /// Folder to scan
    #[arg(default_value = ".")]
    path: PathBuf,

    /// Also write a self-contained HTML report to this file
    #[arg(long, value_name = "FILE")]
    html: Option<PathBuf>,

    /// Rows in the largest-files and churn tables
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u16).range(1..=1000))]
    top: u16,

    /// Only count churn from commits after this date (e.g. "2026-01-01" or "6 months ago")
    #[arg(long, value_name = "WHEN")]
    since: Option<String>,

    /// Don't read git history
    #[arg(long)]
    no_churn: bool,

    /// Threads for the file walk (0 = one per CPU)
    #[arg(long, default_value_t = 0, value_name = "N")]
    threads: usize,

    /// Plain output with no colours (also set by NO_COLOR or when output is piped)
    #[arg(long)]
    no_color: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let opts = Options {
        root: cli.path.clone(),
        top: usize::from(cli.top),
        since: cli.since.clone(),
        churn: !cli.no_churn,
        threads: cli.threads,
    };
    let report = match census::run(&opts) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("census: {e:#}");
            return ExitCode::FAILURE;
        }
    };

    let color = !cli.no_color
        && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
        && std::io::stdout().is_terminal();
    // Older Windows consoles need escape-code support switched on; fall back to plain if refused.
    #[cfg(windows)]
    let color = color && crossterm::ansi_support::supports_ansi();
    let mut out = term::render(&report, color);

    if let Some(path) = &cli.html {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let page = html::render(&report, &text::utc_timestamp(now));
        if let Err(e) = std::fs::write(path, page) {
            eprintln!("census: can't write {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
        out.push_str(&format!("HTML report written to {}\n", path.display()));
    }

    // Ignore a closed pipe (`census | head`).
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(out.as_bytes()).and_then(|_| stdout.flush());
    ExitCode::SUCCESS
}
