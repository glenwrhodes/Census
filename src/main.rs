use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Parser, ValueEnum};

use census::term::ColorChoice;
use census::{COPYRIGHT, Options, display_path, hide_home, html, term, text};

const LONG_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\nCopyright © 2026 Tiny Moosh Games Inc.");

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ColorArg {
    /// Colour only when writing to a terminal and NO_COLOR isn't set
    Auto,
    /// Always colour, even when piped or redirected (for capturing output)
    Always,
    /// Never colour
    Never,
}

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
    #[arg(long, value_name = "WHEN", conflicts_with = "no_churn")]
    since: Option<String>,

    /// Don't read git history
    #[arg(long)]
    no_churn: bool,

    /// Threads for the file walk (0 = one per CPU)
    #[arg(long, default_value_t = 0, value_name = "N")]
    threads: usize,

    /// When to use colours
    #[arg(long, value_enum, value_name = "WHEN", default_value_t = ColorArg::Auto)]
    color: ColorArg,

    /// Same as --color never
    #[arg(long, conflicts_with = "color")]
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
            eprintln!("census: {}", hide_home(&format!("{e:#}")));
            return ExitCode::FAILURE;
        }
    };

    let choice = match (cli.no_color, cli.color) {
        (true, _) | (_, ColorArg::Never) => ColorChoice::Never,
        (_, ColorArg::Always) => ColorChoice::Always,
        (_, ColorArg::Auto) => ColorChoice::Auto,
    };
    let no_color_env = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let term_is_dumb = std::env::var_os("TERM").is_some_and(|v| v == "dumb");
    let color = choice.resolve(no_color_env, term_is_dumb, std::io::stdout().is_terminal());
    // Older Windows consoles need escape-code support switched on. In auto mode fall back to
    // plain text if that's refused; with --color always the codes are written regardless.
    #[cfg(windows)]
    let color = color && (crossterm::ansi_support::supports_ansi() || choice == ColorChoice::Always);
    let mut out = term::render(&report, color);

    if let Some(path) = &cli.html {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let page = html::render(&report, &text::utc_timestamp(now));
        if let Err(e) = std::fs::write(path, page) {
            eprintln!("census: can't write {}: {}", display_path(path), hide_home(&e.to_string()));
            return ExitCode::FAILURE;
        }
        out.push_str(&format!("HTML report written to {}\n", display_path(path)));
    }

    // Ignore a closed pipe (`census | head`).
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(out.as_bytes()).and_then(|_| stdout.flush());
    ExitCode::SUCCESS
}
