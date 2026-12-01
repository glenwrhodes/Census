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

#[test]
fn binary_fails_cleanly_on_bad_path() {
    let output = Command::new(env!("CARGO_BIN_EXE_census")).arg("definitely/not/here").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("census: can't open"));
}
