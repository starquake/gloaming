//! Reading commit dates from real repositories (needs the git command).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use chrono::NaiveDate;
use gloaming_core::git;
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, args: &[&str], date: &str) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repo(dir: &Path, commits: &[(&str, &str)]) {
    std::fs::create_dir_all(dir).unwrap();
    run(dir, &["init", "-q", "-b", "main"], "2026-01-01T12:00:00");
    for (author, date) in commits {
        run(
            dir,
            &[
                "-c",
                &format!("user.email={author}"),
                "-c",
                "user.name=Test",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "x",
            ],
            &format!("{date}T12:00:00"),
        );
    }
}

#[test]
fn collects_one_authors_commits_per_day() {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("git is not installed; skipped");
        return;
    }
    let root = std::env::temp_dir().join(format!("gloaming-git-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    repo(
        &root.join("work/alpha"),
        &[
            ("me@example.com", "2025-01-01"), // before --since
            ("me@example.com", "2026-03-02"),
            ("me@example.com", "2026-03-02"),
            ("other@example.com", "2026-03-03"),
            ("me@example.com", "2026-03-04"),
        ],
    );
    repo(&root.join("beta"), &[("me@example.com", "2026-03-04")]);
    // The same commit in a second clone counts once
    repo(&root.join("beta-copy"), &[("me@example.com", "2026-03-04")]);
    // Too deep for depth 3: root/a/b/gamma/.git is at depth 4
    repo(&root.join("a/b/gamma"), &[("me@example.com", "2026-03-05")]);

    let day = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
    let h = git::collect(&root, "me@example.com", day("2026-01-01"), 3).unwrap();
    assert_eq!(h.get(day("2026-03-02")), ["alpha", "alpha"]);
    assert_eq!(h.get(day("2026-03-03")), Vec::<String>::new());
    // The copy's commit counts once, under whichever clone the directory
    // walk reaches first (directory order, as with `find`)
    let mut on_4: Vec<&String> = h.get(day("2026-03-04")).iter().collect();
    on_4.sort();
    assert!(
        on_4 == ["alpha", "beta"] || on_4 == ["alpha", "beta-copy"],
        "{on_4:?}"
    );
    assert_eq!((h.commit_count(), h.day_count(), h.repo_count()), (4, 2, 2));

    let deeper = git::collect(&root, "me@example.com", day("2026-01-01"), 4).unwrap();
    assert_eq!(deeper.repo_count(), 3);
    std::fs::remove_dir_all(&root).unwrap();
}
