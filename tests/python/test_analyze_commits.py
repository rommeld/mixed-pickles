import os
import subprocess
import sysconfig
from pathlib import Path

import mixed_pickles
import pytest


@pytest.fixture
def repo(tmp_path):
    env = {
        **os.environ,
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_CONFIG_GLOBAL": str(tmp_path / "no-global-config"),
    }

    def git(*args):
        subprocess.run(
            [
                "git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.test", *args
            ],
            cwd=tmp_path,
            env=env,
            check=True,
            capture_output=True,
            text=True,
        )

    git("init", "-b", "main")
    git("commit", "--allow-empty", "-m", "WIP: outside range")
    git("commit", "--allow-empty", "-m", "fix: x #1")
    git("switch", "--detach")
    (tmp_path / ".mixed-pickles.toml").write_text(
        "strict = true\nbranch = ['main']\n", encoding="utf-8"
    )
    return tmp_path, env


def test_python_range_honors_strict_from_file_and_counts_failing_commits(repo):
    path, _ = repo
    with pytest.raises(RuntimeError, match=r"Found 1 commits? with validation issues"):
        mixed_pickles.analyze_commits(path=str(path), range="HEAD^..HEAD")
    mixed_pickles.analyze_commits(path=str(path), range="HEAD^..HEAD", strict=False)


def test_installed_console_script_analyzes_the_selected_range(repo):
    path, env = repo
    script = Path(sysconfig.get_path("scripts")) / (
        "mixed-pickles.exe" if os.name == "nt" else "mixed-pickles"
    )
    result = subprocess.run(
        [script, "--range", "HEAD^..HEAD"],
        cwd=path,
        env=env,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    assert result.returncode == 1, result
    assert not result.stderr
    assert 'Subject: "fix: x #1"' in result.stdout
    assert "outside range" not in result.stdout
    assert "1 error" in result.stdout


class TestAnalyzeCommits:
    """Tests for the analyze_commits function."""

    def test_limit_zero(self):
        """Should handle limit of zero (no commits analyzed)."""
        mixed_pickles.analyze_commits(limit=0)

    def test_raises_when_short_commits_found(self):
        """Should raise RuntimeError when validation issues are found."""
        config = mixed_pickles.ValidationConfig(threshold=1000)
        config.set_severity(
            mixed_pickles.Validation.ShortCommit, mixed_pickles.Severity.Error
        )
        with pytest.raises(RuntimeError, match="validation issues"):
            mixed_pickles.analyze_commits(config=config)

    def test_raises_with_quiet_when_issues_found(self):
        """Should still raise even in quiet mode when issues found."""
        config = mixed_pickles.ValidationConfig(threshold=1000)
        config.set_severity(
            mixed_pickles.Validation.ShortCommit, mixed_pickles.Severity.Error
        )
        with pytest.raises(RuntimeError, match="validation issues"):
            mixed_pickles.analyze_commits(quiet=True, config=config)

    def test_validates_missing_reference(self):
        """Should detect commits missing issue references."""
        config = mixed_pickles.ValidationConfig(threshold=0)
        config.set_severity(
            mixed_pickles.Validation.MissingReference, mixed_pickles.Severity.Error
        )
        # Most real commits lack issue references, so this should raise
        with pytest.raises(RuntimeError, match="validation issues"):
            mixed_pickles.analyze_commits(limit=5, config=config)

    def test_validates_with_multiple_error_types(self):
        """Should detect commits based on configured error types."""
        config = mixed_pickles.ValidationConfig(threshold=0)
        config.set_severity(
            mixed_pickles.Validation.MissingReference, mixed_pickles.Severity.Error
        )
        # Most real commits lack issue references, so this should raise
        with pytest.raises(RuntimeError, match="validation issues"):
            mixed_pickles.analyze_commits(limit=5, config=config)

    def test_with_path_validates_commits(self):
        """Should validate commits when using explicit path."""
        config = mixed_pickles.ValidationConfig(threshold=0)
        config.set_severity(
            mixed_pickles.Validation.MissingReference, mixed_pickles.Severity.Error
        )
        with pytest.raises(RuntimeError, match="validation issues"):
            mixed_pickles.analyze_commits(path=".", limit=5, config=config)


class TestAnalyzeCommitsErrors:
    """Tests for error handling in analyze_commits."""

    def test_non_existent_path(self):
        """Should raise error for non-existent path."""
        with pytest.raises(RuntimeError, match="does not exist|PathNotFound"):
            mixed_pickles.analyze_commits(path="/this/path/does/not/exist")

    def test_path_not_a_repository(self):
        """Should raise error when path is not a git repository."""
        with pytest.raises(RuntimeError, match="not a git repository|NotARepository"):
            mixed_pickles.analyze_commits(path="/tmp")
