//! End-to-end tests on small folders built in a temp directory.

use std::fs;
use std::path::Path;
use std::process::Command;

use census::{ChurnStatus, Options};

fn write(root: &Path, rel: &str, body: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn options(root: &Path) -> Options {
    Options { root: root.to_path_buf(), top: 10, since: None, churn: true, threads: 0 }
}

fn sample_tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // 4 code, 2 comment, 1 blank
    write(root, "src/main.rs", b"// entry point\nfn main() {\n\n    /* say hi */\n    println!(\"hi\");\n    let _url = \"http://x\";\n}\n");
    // 2 code, 1 comment
    write(root, "tools/gen.py", b"# generator\nimport os\nprint(os.name)\n");
    // Ignored by .gitignore, even without a git repo.
    write(root, ".gitignore", b"build/\n");
    write(root, "build/out.rs", b"fn ignored() {}\n");
    // Skipped: unknown language, and binary content with a known extension.
    write(root, "notes.txt", b"hello\n");
    write(root, "data.json", b"{\0\0}");
    dir
}

#[test]
fn scans_a_folder() {
    let dir = sample_tree();
    let mut opts = options(dir.path());
    opts.churn = false;
    let r = census::run(&opts).unwrap();

    assert_eq!(r.summary.files, 2);
    assert_eq!((r.summary.counts.code, r.summary.counts.comment, r.summary.counts.blank), (6, 3, 1));
    assert_eq!(r.skipped, 2);
    let names: Vec<_> = r.summary.languages.iter().map(|l| l.name).collect();
    assert_eq!(names, ["Rust", "Python"]);
    assert_eq!(r.largest[0].path, "src/main.rs");
    assert!(r.largest.iter().all(|f| !f.path.starts_with("build/")));
    assert!(matches!(r.churn, ChurnStatus::Disabled));
}

#[test]
fn reports_churn_as_unavailable_outside_git() {
    let dir = sample_tree();
    let r = census::run(&options(dir.path())).unwrap();
    // The temp folder is not inside a repo on a normal machine; if it is, churn is simply Ready.
    if let ChurnStatus::Unavailable(reason) = &r.churn {
        assert_eq!(reason, "not a git repository");
    }
}

#[test]
fn rejects_a_missing_folder() {
    let dir = tempfile::tempdir().unwrap();
    let err = census::run(&options(&dir.path().join("nope"))).unwrap_err();
    assert!(err.to_string().contains("can't open"));
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=Census Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?} failed");
}

#[test]
fn churn_follows_renames() {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("git not installed; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    write(root, "src/core.rs", b"fn a() {}\n");
    write(root, "README.md", b"# Demo\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "--no-verify", "-m", "first"]);
    write(root, "src/core.rs", b"fn a() {}\nfn b() {}\n");
    git(root, &["commit", "-q", "--no-verify", "-am", "second"]);
    git(root, &["mv", "src/core.rs", "src/engine.rs"]);
    git(root, &["commit", "-q", "--no-verify", "-m", "rename"]);
    write(root, "src/engine.rs", b"fn a() {}\nfn b() {}\nfn c() {}\n");
    git(root, &["commit", "-q", "--no-verify", "-am", "fourth"]);

    let r = census::run(&options(root)).unwrap();
    let ChurnStatus::Ready(churn) = &r.churn else { panic!("churn not ready: {:?}", r.churn) };
    assert_eq!(churn.commits, 4);
    assert_eq!(r.churned_files, 2);
    let engine = &churn.files[0];
    assert_eq!(engine.path, "src/engine.rs");
    assert_eq!(engine.commits, 4);
    assert_eq!(engine.added, 3);
    assert!(churn.files.iter().all(|f| f.path != "src/core.rs"));
}

#[test]
fn binary_prints_tables_and_writes_html() {
    let dir = sample_tree();
    let out_dir = tempfile::tempdir().unwrap();
    let report = out_dir.path().join("report.html");
    let output = Command::new(env!("CARGO_BIN_EXE_census"))
        .arg(dir.path())
        .args(["--no-color", "--html"])
        .arg(&report)
        .output()
        .unwrap();
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Languages"));
    assert!(stdout.contains("Rust"));
    assert!(stdout.contains("HTML report written to"));
    assert!(!stdout.contains('\x1b'));
    let html = fs::read_to_string(&report).unwrap();
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("Tiny Moosh Games Inc."));
}

fn census_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_census"))
}

fn has_git() -> bool {
    Command::new("git").arg("--version").output().is_ok()
}

/// A repo with one commit on 2026-01-10 and one on 2026-03-10.
fn dated_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    for (i, date) in ["2026-01-10T12:00:00", "2026-03-10T12:00:00"].iter().enumerate() {
        write(root, "src/main.rs", "fn main() {}\n".repeat(i + 1).as_bytes());
        git(root, &["add", "-A"]);
        let status = Command::new("git")
            .arg("-C")
            .arg(root)
            .args([
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.autocrlf=false",
            ])
            .args(["commit", "-q", "--no-verify", "-m", "change"])
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .status()
            .unwrap();
        assert!(status.success());
    }
    dir
}

#[test]
fn since_rejects_text_git_cannot_read() {
    if !has_git() {
        return;
    }
    let repo = dated_repo();
    let output = census_bin().arg(repo.path()).args(["--since", "garbage words"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "nothing should be reported for a bad filter");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(r#"--since "garbage words" isn't a date git understands"#), "{stderr}");
}

#[test]
fn since_filters_commits_and_labels_them() {
    if !has_git() {
        return;
    }
    let repo = dated_repo();
    let mut opts = options(repo.path());
    opts.since = Some("2026-02-01".into());
    let r = census::run(&opts).unwrap();
    let ChurnStatus::Ready(churn) = &r.churn else { panic!("churn not ready: {:?}", r.churn) };
    assert_eq!(churn.commits, 1);
    assert_eq!(churn.first.as_deref(), Some("2026-03-10"));
    assert_eq!(r.since.as_deref(), Some("2026-02-01"));

    // Without a filter both commits count.
    let all = census::run(&options(repo.path())).unwrap();
    let ChurnStatus::Ready(churn) = &all.churn else { panic!() };
    assert_eq!(churn.commits, 2);
    assert_eq!(all.since, None);

    let out =
        census_bin().arg(repo.path()).args(["--since", "2026-02-01", "--color", "never"]).output().unwrap();
    assert!(out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains("1 commit · 2026-03-10 → 2026-03-10 · since 2026-02-01")
    );
}

#[test]
fn since_conflicts_with_no_churn() {
    let dir = sample_tree();
    let output = census_bin().arg(dir.path()).args(["--no-churn", "--since", "2026-01-01"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}

/// Removes ANSI escape sequences, checking each one is a complete `ESC [ params m` code.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        assert_eq!(chars.next(), Some('['), "escape without '['");
        loop {
            match chars.next() {
                Some('m') => break,
                Some(p) if p.is_ascii_digit() || p == ';' => {}
                other => panic!("unexpected {other:?} inside an escape code"),
            }
        }
    }
    out
}

/// The timing in the banner changes between runs.
fn without_timing(s: &str) -> String {
    let Some(at) = s.find("scanned in ") else { return s.to_string() };
    let rest = &s[at + "scanned in ".len()..];
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    format!("{}scanned in N{}", &s[..at], &rest[digits..])
}

fn run_bin(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> std::process::Output {
    let mut cmd = census_bin();
    cmd.arg(dir).args(args).env_remove("NO_COLOR").env_remove("TERM");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "census {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    out
}

#[test]
fn color_always_colours_piped_output() {
    let dir = sample_tree();
    let colored = String::from_utf8(run_bin(dir.path(), &["--color", "always"], &[]).stdout).unwrap();
    let plain = String::from_utf8(run_bin(dir.path(), &["--color", "never"], &[]).stdout).unwrap();

    assert!(colored.contains("\x1b[1m"), "bold headers");
    assert!(colored.contains("\x1b[38;2;"), "24-bit language colours");
    assert!(!plain.contains('\x1b'));
    // Every styled span is closed, so nothing bleeds into the next line or the shell prompt.
    let resets = colored.matches("\x1b[0m").count();
    let opens = colored.matches('\x1b').count() - resets;
    assert_eq!(opens, resets);
    for line in colored.lines().filter(|l| l.contains('\x1b')) {
        assert_eq!(line.rfind('\x1b'), line.rfind("\x1b[0m"), "style left open at end of line: {line:?}");
    }
    // Colour changes nothing but the codes: the tables line up exactly as in plain output.
    assert_eq!(without_timing(&strip_ansi(&colored)), without_timing(&plain));
}

#[test]
fn color_settings_and_no_color() {
    let dir = sample_tree();
    let has_codes = |args: &[&str], env: &[(&str, &str)]| {
        String::from_utf8(run_bin(dir.path(), args, env).stdout).unwrap().contains('\x1b')
    };
    // Tests run with stdout piped, so auto means plain.
    assert!(!has_codes(&[], &[]));
    assert!(!has_codes(&["--color", "auto"], &[]));
    assert!(!has_codes(&["--no-color"], &[]));
    assert!(!has_codes(&["--color", "never"], &[]));
    // An explicit --color always wins over NO_COLOR.
    assert!(has_codes(&["--color", "always"], &[("NO_COLOR", "1")]));

    let both = census_bin().arg(dir.path()).args(["--no-color", "--color", "always"]).output().unwrap();
    assert_eq!(both.status.code(), Some(2), "--no-color and --color can't be combined");
}

#[test]
fn home_folder_is_hidden_in_messages() {
    let dir = sample_tree();
    let home = tempfile::tempdir().unwrap();
    let home_path = std::fs::canonicalize(home.path()).unwrap();
    let home_str = home_path.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let report = home_path.join("out").join("report.html");
    fs::create_dir_all(report.parent().unwrap()).unwrap();
    let fake_home = [("USERPROFILE", home_str.as_str()), ("HOME", home_str.as_str())];

    let ok = run_bin(dir.path(), &["--no-color", "--html", report.to_str().unwrap()], &fake_home);
    let stdout = String::from_utf8(ok.stdout).unwrap();
    let sep = std::path::MAIN_SEPARATOR;
    assert!(stdout.contains(&format!("HTML report written to ~{sep}out{sep}report.html")), "{stdout}");
    assert!(!stdout.contains(&home_str));

    let missing = home_path.join("missing");
    let bad = census_bin().arg(&missing).envs(fake_home).output().unwrap();
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(stderr.starts_with(&format!("census: can't open ~{sep}missing")), "{stderr}");
    assert!(!stderr.contains(&home_str));

    let unwritable = home_path.join("no-such-folder").join("r.html");
    let bad = census_bin()
        .arg(dir.path())
        .args(["--no-color", "--html"])
        .arg(&unwritable)
        .envs(fake_home)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(stderr.starts_with(&format!("census: can't write ~{sep}no-such-folder")), "{stderr}");
    assert!(!stderr.contains(&home_str));
}

#[test]
fn binary_fails_cleanly_on_bad_path() {
    let output = Command::new(env!("CARGO_BIN_EXE_census")).arg("definitely/not/here").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("census: can't open"));
}
