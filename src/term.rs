//! Terminal output: a banner and rounded tables for languages, largest files and churn.

use std::fmt::Write;

use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL_CONDENSED;
use comfy_table::{Cell, CellAlignment, ContentArrangement, Table};

use crate::text::{bar, bytes, percent, plural, thousands, truncate_middle};
use crate::{ChurnStatus, Report, lang, palette};

const PATH_WIDTH: usize = 56;
const SHARE_BAR: usize = 16;
const ACTIVITY_BAR: usize = 12;

/// The `--color` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

impl ColorChoice {
    /// Whether to colour the output. `Always` and `Never` are explicit and win over everything;
    /// `Auto` colours only a terminal, and not when `NO_COLOR` is set or `TERM` is `dumb`.
    pub fn resolve(self, no_color_env: bool, term_is_dumb: bool, is_terminal: bool) -> bool {
        match self {
            ColorChoice::Always => true,
            ColorChoice::Never => false,
            ColorChoice::Auto => is_terminal && !no_color_env && !term_is_dumb,
        }
    }
}

struct Painter {
    color: bool,
}

impl Painter {
    fn paint(&self, s: &str, sgr: &str) -> String {
        if self.color { format!("\x1b[{sgr}m{s}\x1b[0m") } else { s.to_string() }
    }
    fn bold(&self, s: &str) -> String {
        self.paint(s, "1")
    }
    fn dim(&self, s: &str) -> String {
        self.paint(s, "2")
    }
    fn hex(&self, s: &str, hex: &str) -> String {
        let (r, g, b) = palette::rgb(hex);
        self.paint(s, &format!("38;2;{r};{g};{b}"))
    }
    fn heading(&self, s: &str) -> String {
        format!("{} {}", self.hex("▌", palette::DARK[0]), self.bold(s))
    }
}

/// Renders the whole report. With `color` off the output is plain text (no escape codes).
pub fn render(r: &Report, color: bool) -> String {
    let p = Painter { color };
    let mut out = String::new();
    let s = &r.summary;

    let badge = p.paint(" CENSUS ", "1;38;2;255;255;255;48;2;37;125;224");
    let _ = writeln!(out, "\n{badge}  {}  {}", p.bold(&r.root_name), p.dim(&r.root));
    let _ = writeln!(
        out,
        "{}\n",
        p.dim(&format!(
            "{} · {} · {} · {} · scanned in {} ms",
            plural(s.files, "file", "files"),
            plural(s.counts.total(), "line", "lines"),
            plural(s.languages.len() as u64, "language", "languages"),
            bytes(s.bytes),
            r.elapsed.as_millis()
        ))
    );

    if s.languages.is_empty() {
        let _ = writeln!(out, "No source files found.\n");
    } else {
        languages(&mut out, r, &p);
        largest(&mut out, r, &p);
    }
    churn(&mut out, r, &p);

    if r.skipped > 0 {
        let _ = writeln!(
            out,
            "{}",
            p.dim(&format!(
                "{} skipped (binary or not a known language).",
                plural(r.skipped, "file", "files")
            ))
        );
    }
    if !r.errors.is_empty() {
        let _ = writeln!(
            out,
            "{}",
            p.dim(&format!("{} could not be read.", plural(r.errors.len() as u64, "path", "paths")))
        );
    }
    out
}

fn table(p: &Painter, headers: &[&str], right: &[usize]) -> Table {
    let mut t = Table::new();
    t.load_preset(UTF8_FULL_CONDENSED)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic);
    if !p.color {
        t.force_no_tty();
    }
    t.set_header(headers.iter().map(|h| Cell::new(p.bold(h))));
    for &i in right {
        if let Some(c) = t.column_mut(i) {
            c.set_cell_alignment(CellAlignment::Right);
        }
    }
    t
}

fn lang_color(r: &Report, name: &str) -> &'static str {
    match r.summary.slot_for(name) {
        Some(slot) => palette::DARK[slot],
        None => palette::OTHER_DARK,
    }
}

fn lang_label(p: &Painter, r: &Report, name: &str) -> String {
    format!("{} {name}", p.hex("●", lang_color(r, name)))
}

fn languages(out: &mut String, r: &Report, p: &Painter) {
    let s = &r.summary;
    let mut t = table(
        p,
        &["Language", "Files", "Code", "Comments", "Blank", "Total", "Share of code"],
        &[1, 2, 3, 4, 5],
    );
    for l in &s.languages {
        let share = percent(l.counts.code, s.counts.code);
        t.add_row(vec![
            lang_label(p, r, l.name),
            thousands(l.files),
            thousands(l.counts.code),
            thousands(l.counts.comment),
            thousands(l.counts.blank),
            thousands(l.counts.total()),
            format!("{} {share:>5.1}%", p.hex(&bar(share / 100.0, SHARE_BAR), lang_color(r, l.name))),
        ]);
    }
    t.add_row(vec![
        p.bold("Total"),
        p.bold(&thousands(s.files)),
        p.bold(&thousands(s.counts.code)),
        p.bold(&thousands(s.counts.comment)),
        p.bold(&thousands(s.counts.blank)),
        p.bold(&thousands(s.counts.total())),
        String::new(),
    ]);
    let _ = writeln!(out, "{}\n{t}\n", p.heading("Languages"));
}

fn largest(out: &mut String, r: &Report, p: &Painter) {
    let mut t = table(p, &["#", "File", "Language", "Lines", "Code", "Size"], &[0, 3, 4, 5]);
    for (i, f) in r.largest.iter().enumerate() {
        t.add_row(vec![
            p.dim(&(i + 1).to_string()),
            truncate_middle(&f.path, PATH_WIDTH),
            lang_label(p, r, f.language.name),
            thousands(f.counts.total()),
            thousands(f.counts.code),
            bytes(f.bytes),
        ]);
    }
    let _ = writeln!(out, "{}\n{t}\n", p.heading("Largest files"));
}

fn churn(out: &mut String, r: &Report, p: &Painter) {
    let c = match &r.churn {
        ChurnStatus::Ready(c) => c,
        ChurnStatus::Unavailable(reason) => {
            let _ = writeln!(out, "{}  {}\n", p.heading("Churn"), p.dim(&format!("skipped: {reason}")));
            return;
        }
        ChurnStatus::Disabled => return,
    };
    let mut sub = plural(u64::from(c.commits), "commit", "commits");
    if let (Some(first), Some(last)) = (&c.first, &c.last) {
        let _ = write!(sub, " · {first} → {last}");
    }
    if let Some(since) = &r.since {
        let _ = write!(sub, " · since {since}");
    }
    let _ = write!(sub, " · {} changed", plural(r.churned_files as u64, "file", "files"));
    let _ = writeln!(out, "{}  {}", p.heading("Most-changed files"), p.dim(&sub));
    if c.files.is_empty() {
        let _ = writeln!(out, "{}\n", p.dim("No changes to files in this folder."));
        return;
    }

    let max = c.files.iter().map(|f| f.commits).max().unwrap_or(1).max(1);
    let mut t = table(p, &["#", "File", "Commits", "Activity", "Added", "Deleted"], &[0, 2, 4, 5]);
    for (i, f) in c.files.iter().enumerate() {
        let color = match lang::detect(std::path::Path::new(&f.path)) {
            Some(l) => lang_color(r, l.name),
            None => palette::OTHER_DARK,
        };
        t.add_row(vec![
            p.dim(&(i + 1).to_string()),
            truncate_middle(&f.path, PATH_WIDTH),
            thousands(u64::from(f.commits)),
            p.hex(&bar(f64::from(f.commits) / f64::from(max), ACTIVITY_BAR), color),
            delta(p, "+", f.added, "#53c556"),
            delta(p, "−", f.deleted, "#eb6263"),
        ]);
    }
    let _ = writeln!(out, "{t}\n");
}

/// `+12` / `−3` in the given colour; a zero is dimmed so it doesn't draw the eye.
fn delta(p: &Painter, sign: &str, n: u64, hex: &str) -> String {
    let text = format!("{sign}{}", thousands(n));
    if n == 0 { p.dim(&text) } else { p.hex(&text, hex) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::churn::{Churn, FileChurn};
    use crate::count::LineCounts;
    use crate::lang::by_name;
    use crate::stats;
    use crate::walk::FileStat;
    use std::time::Duration;

    fn sample(churn: ChurnStatus) -> Report {
        let files = vec![
            FileStat {
                path: "src/main.rs".into(),
                language: by_name("Rust").unwrap(),
                counts: LineCounts { code: 1200, comment: 100, blank: 50 },
                bytes: 40_000,
            },
            FileStat {
                path: "tools/build.py".into(),
                language: by_name("Python").unwrap(),
                counts: LineCounts { code: 30, comment: 4, blank: 6 },
                bytes: 900,
            },
        ];
        Report {
            root: "/work/demo".into(),
            root_name: "demo".into(),
            summary: stats::summarize(&files),
            largest: stats::largest(&files, 10),
            churn,
            churned_files: 1,
            skipped: 3,
            errors: vec![],
            elapsed: Duration::from_millis(12),
            since: None,
        }
    }

    #[test]
    fn plain_output_has_tables_and_no_escape_codes() {
        let churn = Churn {
            commits: 4,
            first: Some("2026-11-01".into()),
            last: Some("2026-11-30".into()),
            files: vec![FileChurn { path: "src/main.rs".into(), commits: 4, added: 1500, deleted: 300 }],
        };
        let out = render(&sample(ChurnStatus::Ready(churn)), false);
        assert!(!out.contains('\x1b'));
        for needle in [
            "CENSUS",
            "Languages",
            "Rust",
            "Python",
            "1,200",
            "1,390",
            "Largest files",
            "src/main.rs",
            "39 KiB",
            "Most-changed files",
            "4 commits · 2026-11-01 → 2026-11-30",
            "+1,500",
            "−300",
            "3 files skipped",
        ] {
            assert!(out.contains(needle), "missing {needle:?} in:\n{out}");
        }
        assert!(out.contains('╭') && out.contains('╯'));
    }

    #[test]
    fn color_choice() {
        use ColorChoice::*;
        // (no_color_env, term_is_dumb, is_terminal)
        assert!(Auto.resolve(false, false, true));
        assert!(!Auto.resolve(false, false, false), "piped output stays plain in auto mode");
        assert!(!Auto.resolve(true, false, true), "NO_COLOR turns auto off");
        assert!(!Auto.resolve(false, true, true), "TERM=dumb turns auto off");
        assert!(Always.resolve(true, true, false), "always wins over NO_COLOR and pipes");
        assert!(!Never.resolve(false, false, true));
    }

    #[test]
    fn churn_reason_is_shown_when_unavailable() {
        let out = render(&sample(ChurnStatus::Unavailable("not a git repository".into())), false);
        assert!(out.contains("skipped: not a git repository"));
    }

    #[test]
    fn color_output_uses_escape_codes() {
        let out = render(&sample(ChurnStatus::Disabled), true);
        assert!(out.contains("\x1b[1m"));
        assert!(!out.contains("Most-changed"));
    }
}
