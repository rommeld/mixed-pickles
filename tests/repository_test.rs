use std::process::{Command, Output};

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
        Command::new(env!("CARGO_BIN_EXE_mixed-pickles"))
            .current_dir(self.0.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.0.path().join("no-global-config"))
            .args(args)
            .output()
            .unwrap()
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
    let outside = Repo(tempfile::tempdir().unwrap());
    let output = outside.lint(&["--no-config", "--branch", "main"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not a git repository"), "{stderr}");
    assert!(!stderr.contains("Skipping"), "{stderr}");
}
