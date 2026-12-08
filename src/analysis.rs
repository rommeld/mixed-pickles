//! Shared analysis policy for the CLI and Python API.

use std::{fmt, path::Path};

use crate::{
    branch::matches_any_pattern,
    commit::Commit,
    error::CLIError,
    git::Repository,
    validation::{CommitFindings, Finding, Severity, ValidationConfig, validate_commits},
};

pub(crate) enum AnalysisOutcome {
    Analyzed(AnalysisReport),
    Skipped(SkipReason),
}

pub(crate) struct AnalysisReport {
    pub total_commits: usize,
    pub threshold: usize,
    pub has_range: bool,
    commits: Vec<Commit>,
    findings: Vec<CommitFindings>,
}

pub(crate) struct ValidationResult<'a> {
    pub commit: &'a Commit,
    pub findings: &'a [Finding],
}

impl AnalysisReport {
    pub fn analyzed_count(&self) -> usize {
        self.commits.len()
    }

    pub fn has_findings(&self) -> bool {
        !self.findings.is_empty()
    }

    pub fn results(&self) -> impl ExactSizeIterator<Item = ValidationResult<'_>> {
        self.findings.iter().map(|result| ValidationResult {
            commit: &self.commits[result.index],
            findings: &result.findings,
        })
    }

    pub fn check_status(&self) -> Result<(), CLIError> {
        let failed = self
            .findings
            .iter()
            .filter(|result| {
                result
                    .findings
                    .iter()
                    .any(|f| f.severity == Severity::Error)
            })
            .count();
        if failed == 0 {
            Ok(())
        } else {
            Err(CLIError::ValidationFailed(failed))
        }
    }
}

pub(crate) enum SkipReason {
    DetachedHead,
    BranchMismatch {
        branch: String,
        patterns: Vec<String>,
    },
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DetachedHead => write!(f, "detached HEAD state"),
            Self::BranchMismatch { branch, patterns } => {
                write!(f, "branch {branch:?} does not match patterns {patterns:?}")
            }
        }
    }
}

pub(crate) fn analyze(
    path: &Path,
    limit: Option<usize>,
    range: Option<&str>,
    mut config: ValidationConfig,
    strict: Option<bool>,
) -> Result<AnalysisOutcome, CLIError> {
    let repo = Repository::open(path)?;
    if range.is_none() && !config.branches.is_empty() {
        let Some(branch) = repo.branch()? else {
            return Ok(AnalysisOutcome::Skipped(SkipReason::DetachedHead));
        };
        if !matches_any_pattern(&branch, &config.branches)? {
            return Ok(AnalysisOutcome::Skipped(SkipReason::BranchMismatch {
                branch,
                patterns: config.branches,
            }));
        }
    }

    let (commits, total_commits) = if let Some(selection) = repo.selection(range)? {
        let commits = repo.fetch(&selection, limit)?;
        let total = if limit.is_some_and(|max| max == commits.len()) {
            repo.count(&selection)?
        } else {
            commits.len()
        };
        (commits, total)
    } else {
        (Vec::new(), 0)
    };

    config.strict = strict.unwrap_or(config.strict);
    let findings = validate_commits(&commits, &config);
    Ok(AnalysisOutcome::Analyzed(AnalysisReport {
        total_commits,
        threshold: config.threshold,
        has_range: range.is_some(),
        commits,
        findings,
    }))
}
