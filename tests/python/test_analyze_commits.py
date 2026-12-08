import os
import subprocess
import sysconfig
from pathlib import Path

import mixed_pickles
import pytest


@pytest.fixture
def git_repo(tmp_path):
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
    return tmp_path, env, git


@pytest.fixture
def range_repo(git_repo):
    path, env, git = git_repo
    git("commit", "--allow-empty", "-m", "WIP: outside range")
    git("commit", "--allow-empty", "-m", "fix: x #1")
    git("switch", "--detach")
    (path / ".mixed-pickles.toml").write_text(
        "strict = true\nbranch = ['main']\n", encoding="utf-8"
    )
    return path, env


def test_python_range_honors_strict_from_file_and_counts_failing_commits(range_repo):
    path, _ = range_repo
    with pytest.raises(RuntimeError, match=r"Found 1 commits? with validation issues"):
        mixed_pickles.analyze_commits(path=str(path), range="HEAD^..HEAD")
    mixed_pickles.analyze_commits(path=str(path), range="HEAD^..HEAD", strict=False)


def test_installed_console_script_analyzes_the_selected_range(range_repo):
    path, env = range_repo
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
    @pytest.fixture
    def short_commit_scan(self, git_repo):
        path, _, git = git_repo
        git("commit", "--allow-empty", "-m", "fix: x #1")
        config = mixed_pickles.ValidationConfig()
        config.set_severity(
            mixed_pickles.Validation.ShortCommit, mixed_pickles.Severity.Error
        )
        return str(path), config

    def test_limit_zero_skips_short_commit(self, short_commit_scan):
        path, config = short_commit_scan
        mixed_pickles.analyze_commits(path=path, limit=0, config=config)

    @pytest.mark.parametrize("quiet", [False, True])
    def test_short_commit_raises(self, short_commit_scan, quiet):
        path, config = short_commit_scan
        with pytest.raises(RuntimeError, match=r"Found 1 commits? with validation issues"):
            mixed_pickles.analyze_commits(path=path, quiet=quiet, config=config)

    @pytest.mark.parametrize("reference", ["", " #3"], ids=["missing", "present"])
    def test_validates_missing_reference(self, git_repo, reference, capfd):
        path, _, git = git_repo
        git("commit", "--allow-empty", "-m", f"fix: handle timeout{reference}")
        config = mixed_pickles.ValidationConfig(threshold=0)
        config.set_severity(
            mixed_pickles.Validation.MissingReference, mixed_pickles.Severity.Error
        )
        if reference:
            mixed_pickles.analyze_commits(path=str(path), limit=1, config=config)
            assert "Missing issue reference" not in capfd.readouterr().out
        else:
            with pytest.raises(RuntimeError, match=r"Found 1 commits? with validation issues"):
                mixed_pickles.analyze_commits(path=str(path), limit=1, config=config)
            assert "Missing issue reference" in capfd.readouterr().out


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
