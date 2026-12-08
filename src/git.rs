//! Git repository access and commit selection.

use std::{
    ffi::OsStr,
    path::Path,
    process::{Command, Output},
};

use crate::{commit::Commit, error::CLIError};

pub(crate) struct Repository<'a> {
    dir: &'a Path,
}

impl<'a> Repository<'a> {
    pub fn open(dir: &'a Path) -> Result<Self, CLIError> {
        if !dir.try_exists()? {
            return Err(CLIError::PathNotFound(dir.to_path_buf()));
        }
        let repo = Self { dir };
        let output = repo.git(["rev-parse", "--git-dir"])?;
        if !output.status.success() {
            if String::from_utf8_lossy(&output.stderr).contains("not a git repository") {
                return Err(CLIError::NotARepository(dir.to_path_buf()));
            }
            return Err(git_error(&output));
        }
        Ok(repo)
    }

    fn git(&self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Result<Output, CLIError> {
        Ok(Command::new("git")
            .current_dir(self.dir)
            .env("LC_ALL", "C")
            .args(args)
            .output()?)
    }

    fn symbolic_head(&self) -> Result<Option<String>, CLIError> {
        let output = self.git(["symbolic-ref", "--quiet", "HEAD"])?;
        match output.status.code() {
            Some(0) => Ok(Some(
                String::from_utf8_lossy(&output.stdout)
                    .trim_end_matches(['\r', '\n'])
                    .into(),
            )),
            Some(1) => Ok(None),
            _ => Err(git_error(&output)),
        }
    }

    pub fn branch(&self) -> Result<Option<String>, CLIError> {
        self.symbolic_head()?
            .map(|name| {
                name.strip_prefix("refs/heads/")
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        CLIError::GitCommandFailed(format!("HEAD points to {name}, not a branch"))
                    })
            })
            .transpose()
    }

    fn resolve_commit(&self, revision: &str) -> Result<Option<String>, CLIError> {
        let commit = format!("{revision}^{{commit}}");
        let output = self.git([
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &commit,
        ])?;
        match output.status.code() {
            Some(0) => Ok(Some(
                String::from_utf8_lossy(&output.stdout).trim_end().into(),
            )),
            Some(1) if output.stderr.is_empty() => Ok(None),
            _ => Err(git_error(&output)),
        }
    }

    /// Resolve refs once so counting and fetching analyze the same history.
    pub fn selection(&self, range: Option<&str>) -> Result<Option<String>, CLIError> {
        if let Some(range) = range {
            let (base, tip) = range
                .split_once("..")
                .filter(|(base, tip)| {
                    !base.is_empty()
                        && !tip.is_empty()
                        && !tip.starts_with('.')
                        && !tip.contains("..")
                })
                .ok_or_else(|| CLIError::InvalidRange(range.into()))?;
            let resolve = |revision: &str| {
                self.resolve_commit(revision)?
                    .ok_or_else(|| CLIError::InvalidRevision(revision.into()))
            };
            return Ok(Some(format!("{}..{}", resolve(base)?, resolve(tip)?)));
        }

        if let Some(head) = self.resolve_commit("HEAD")? {
            return Ok(Some(head));
        }
        // An unborn branch has a symbolic HEAD but no branch ref yet.
        if let Some(name) = self.symbolic_head()? {
            let output = self.git(["show-ref", "--verify", "--quiet", "--", &name])?;
            match output.status.code() {
                Some(1) if output.stderr.is_empty() => return Ok(None),
                Some(0) => {}
                _ => return Err(git_error(&output)),
            }
        }
        Err(CLIError::InvalidRevision("HEAD".into()))
    }

    pub fn fetch(&self, selection: &str, limit: Option<usize>) -> Result<Vec<Commit>, CLIError> {
        let mut args = vec![
            "log",
            "-z",
            "--no-show-signature",
            "--no-notes",
            "--no-color",
            "--pretty=tformat:%H%x00%an%x00%ae%x00%s",
        ];
        let limit_arg;
        if let Some(n) = limit {
            limit_arg = format!("--max-count={n}");
            args.push(&limit_arg);
        }
        args.extend([selection, "--"]);
        let output = self.git(args)?;
        if !output.status.success() {
            return Err(git_error(&output));
        }

        // Git emits three field separators plus one record terminator per commit.
        let text = String::from_utf8_lossy(&output.stdout);
        let fields: Vec<&str> = text.split_terminator('\0').collect();
        let (records, remainder) = fields.as_chunks::<4>();
        if !remainder.is_empty() || (!text.is_empty() && !text.ends_with('\0')) {
            return Err(CLIError::GitCommandFailed(
                "could not parse git log records".into(),
            ));
        }
        Ok(records
            .iter()
            .map(|[hash, name, email, subject]| Commit {
                hash: (*hash).into(),
                author_name: (*name).into(),
                author_email: (*email).into(),
                subject: (*subject).into(),
            })
            .collect())
    }

    pub fn count(&self, selection: &str) -> Result<usize, CLIError> {
        let output = self.git(["rev-list", "--count", selection, "--"])?;
        if !output.status.success() {
            return Err(git_error(&output));
        }
        String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .map_err(|_| CLIError::GitCommandFailed("could not parse commit count".into()))
    }
}

fn git_error(output: &Output) -> CLIError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr = stderr.trim();
    CLIError::GitCommandFailed(if stderr.is_empty() {
        output.status.to_string()
    } else {
        stderr.into()
    })
}
