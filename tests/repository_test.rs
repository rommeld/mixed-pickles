use std::{
    path::Path,
    process::{Command, Output},
};

fn lint_at(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mixed-pickles"))
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join("no-global-config"))
        .args(args)
        .output()
        .unwrap()
}

struct Repo(tempfile::TempDir);

impl Repo {
    fn new() -> Self {
        let repo = Self(tempfile::tempdir().unwrap());
        repo.git(&["init", "-b", "main"]);
        repo
    }

    fn git(&self, args: &[&str]) {
        let output = Command::new("git")
            .current_dir(self.0.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.0.path().join("no-global-config"))
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.test",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
    }

    fn commit(&self, subject: &str) {
        self.git(&[
            "commit",
            "--allow-empty",
            "--allow-empty-message",
            "-m",
            subject,
        ]);
    }

    fn lint(&self, args: &[&str]) -> Output {
        lint_at(self.0.path(), args)
    }

    fn config(&self, content: &str) {
        std::fs::write(self.0.path().join(".mixed-pickles.toml"), content).unwrap();
    }
}

#[test]
fn empty_subject_keeps_its_record_and_neighbors() {
    let repo = Repo::new();
    repo.commit("fix: handle a|b #1");
    repo.commit("");
    repo.commit("feat: add account synchronization worker #3");
    repo.commit("feat: add sync #2");

    let output = repo.lint(&["--no-config", "--error", "short"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Analyzed 4 commits of 4"), "{stdout}");
    assert!(!stdout.contains("synchronization worker"), "{stdout}");
    for subject in ["feat: add sync #2", "", "fix: handle a|b #1"] {
        assert!(
            stdout.contains(&format!("Subject: \"{subject}\"")),
            "{stdout}"
        );
    }
}

#[test]
fn empty_history_and_subdirectory_are_valid() {
    let repo = Repo::new();
    std::fs::create_dir(repo.0.path().join("src")).unwrap();
    let output = repo.lint(&["--no-config", "--path", "src"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "No commits found in repository."
    );
}

#[test]
fn config_strict_applies_unless_overridden() {
    let repo = Repo::new();
    repo.commit("fix: x #1");
    repo.config("strict = true\n");

    let output = repo.lint(&[]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 error"));
    let output = repo.lint(&["--no-strict"]);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 warning"));
}

#[test]
fn short_rule_cannot_hide_an_imperative_error() {
    let repo = Repo::new();
    repo.commit("feat: Added sync #123");
    for args in [
        vec!["--disable", "short"],
        vec!["--ignore", "short"],
        vec![],
    ] {
        let mut flags = vec!["--no-config", "--error", "imperative"];
        flags.extend(args);
        let output = repo.lint(&flags);
        assert_eq!(output.status.code(), Some(1), "{flags:?}: {output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("Non-imperative mood"));
    }
}

#[test]
fn branch_matching_uses_the_full_ref_and_documented_wildcards() {
    let repo = Repo::new();
    repo.commit("WIP");
    repo.git(&["tag", "main"]);
    let output = repo.lint(&["--no-config", "--branch", "main"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");

    for (branch, pattern) in [("release-é", "release-?"), ("x/c/no/c/def", "**/c/*")] {
        repo.git(&["switch", "-c", branch]);
        let output = repo.lint(&["--no-config", "--branch", pattern]);
        assert_eq!(output.status.code(), Some(1), "{pattern}: {output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("Work-in-progress"));
    }
}

#[test]
fn detached_range_checks_only_selected_commits_and_overrides_configured_branches() {
    let repo = Repo::new();
    repo.commit("WIP: outside range");
    repo.commit("fix: x #1");
    repo.config("branch = ['main']\n");
    repo.git(&["switch", "--detach"]);

    let skipped = repo.lint(&[]);
    assert!(skipped.status.success(), "{skipped:?}");
    assert!(String::from_utf8_lossy(&skipped.stderr).contains("detached HEAD"));
    let checked = repo.lint(&["--range", "HEAD^..HEAD"]);
    assert!(checked.status.success(), "{checked:?}");
    let stdout = String::from_utf8_lossy(&checked.stdout);
    assert!(stdout.contains("Subject: \"fix: x #1\""), "{stdout}");
    assert!(!stdout.contains("outside range"), "{stdout}");

    let conflict = repo.lint(&["--range", "HEAD^..HEAD", "--branch", "main"]);
    assert_eq!(conflict.status.code(), Some(2), "{conflict:?}");
    let invalid = repo.lint(&["--range", "no-such-ref..HEAD"]);
    assert_eq!(invalid.status.code(), Some(1), "{invalid:?}");
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("no-such-ref"));
}

#[test]
fn non_repository_is_not_a_branch_skip() {
    let outside = tempfile::tempdir().unwrap();
    let output = lint_at(outside.path(), &["--no-config", "--branch", "main"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not a git repository"), "{stderr}");
    assert!(!stderr.contains("Skipping"), "{stderr}");
}

#[test]
fn limit_and_threshold_flags_select_and_report_the_latest_commit() {
    let repo = Repo::new();
    repo.commit("fix: older subject #1");
    repo.commit("fix: newest subject #2");
    std::fs::create_dir(repo.0.path().join("src")).unwrap();

    let output = repo.lint(&[
        "--no-config",
        "--path",
        "src",
        "-l",
        "1",
        "-t",
        "40",
        "--error=short",
    ]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Analyzed 1 commit of 2 total in src (threshold: 40 chars)"),
        "{stdout}"
    );
    assert!(
        stdout.lines().any(|line| line.starts_with("Commit ")
            && line.ends_with(" by Fixture <fixture@example.test>")),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "  Subject: \"fix: newest subject #2\""),
        "{stdout}"
    );
    assert!(!stdout.contains("older subject"), "{stdout}");
    assert!(
        stdout.contains("Summary: 1 commit with issues (1 error, 0 warnings)"),
        "{stdout}"
    );
}

#[test]
fn quiet_hides_clean_and_skipped_runs_but_reports_findings() {
    let repo = Repo::new();
    repo.commit("fix: x #1");
    let findings = repo.lint(&["--no-config", "--quiet"]);
    assert_eq!(findings.status.code(), Some(0), "{findings:?}");
    assert!(String::from_utf8_lossy(&findings.stdout).contains("1 warning"));

    for args in [
        ["--no-config", "-q", "--threshold=1"],
        ["--no-config", "-q", "--branch=other"],
    ] {
        let output = repo.lint(&args);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(
            output.stdout.is_empty() && output.stderr.is_empty(),
            "{output:?}"
        );
    }
}

#[test]
fn explicit_file_and_cli_overrides_have_precedence() {
    let repo = Repo::new();
    repo.commit("fix: x #1");
    repo.config("branch = ['other']\n");
    std::fs::write(
        repo.0.path().join("policy.toml"),
        "threshold = 50\n[severity]\nshort = 'error'\n",
    )
    .unwrap();

    let configured = repo.lint(&["--config", "policy.toml"]);
    assert_eq!(configured.status.code(), Some(1), "{configured:?}");
    assert!(String::from_utf8_lossy(&configured.stdout).contains("1 error"));

    let overridden = repo.lint(&["--config", "policy.toml", "--threshold=1"]);
    assert_eq!(overridden.status.code(), Some(0), "{overridden:?}");
    assert_eq!(
        String::from_utf8_lossy(&overridden.stdout).trim(),
        "Commit messages are adequately executed."
    );

    let branch = repo.lint(&["--branch=other", "--branch=main", "--strict"]);
    assert_eq!(branch.status.code(), Some(1), "{branch:?}");
    assert!(String::from_utf8_lossy(&branch.stdout).contains("1 error"));
}

#[test]
fn invalid_cli_inputs_have_specific_errors() {
    let repo = Repo::new();
    for (flag, code, message) in [
        ("--unknown-flag", 2, "unexpected argument"),
        ("--limit=abc", 2, "invalid value"),
        ("--threshold=abc", 2, "invalid value"),
        ("--path=missing", 1, "does not exist"),
        (
            "--config=missing.toml",
            1,
            "failed to read config file 'missing.toml'",
        ),
        ("--error=bogus", 1, "unknown validation type"),
        ("--disable=bogus", 1, "unknown validation type"),
    ] {
        let output = repo.lint(&[flag]);
        assert_eq!(output.status.code(), Some(code), "{flag}: {output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.to_lowercase().contains(message), "{flag}: {stderr}");
        assert!(output.stdout.is_empty(), "{flag}: {output:?}");
    }
}

#[test]
fn validation_aliases_work_the_same_in_cli_and_toml() {
    let repo = Repo::new();
    repo.commit("feat: add account synchronization worker");
    repo.config("[severity]\nref = 'error'\n");

    for args in [&["--no-config", "--error=missing-reference"][..], &[]] {
        let output = repo.lint(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 error"));
    }

    let disabled = repo.lint(&["--disable=missing-reference"]);
    assert_eq!(disabled.status.code(), Some(0), "{disabled:?}");
    assert!(!String::from_utf8_lossy(&disabled.stdout).contains("Missing issue reference"));
}

#[test]
fn severity_flags_override_file_settings_and_each_other() {
    let repo = Repo::new();
    repo.commit("fix: x #1");
    repo.config("[severity]\nshort = 'error'\n");

    let warning = repo.lint(&["--warn=short"]);
    assert_eq!(warning.status.code(), Some(0), "{warning:?}");
    assert!(String::from_utf8_lossy(&warning.stdout).contains("0 errors, 1 warning"));

    let ignored = repo.lint(&["--warn=short", "--ignore=short", "--strict", "--quiet"]);
    assert_eq!(ignored.status.code(), Some(0), "{ignored:?}");
    assert!(
        ignored.stdout.is_empty() && ignored.stderr.is_empty(),
        "{ignored:?}"
    );
}

#[test]
fn severity_aliases_cannot_assign_the_same_rule_twice() {
    let repo = Repo::new();
    repo.config("[severity]\nreference = 'error'\nmissing-reference = 'warning'\n");
    let output = repo.lint(&[]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("multiple severity settings for MissingReference")
    );
}
