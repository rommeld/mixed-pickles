//! Mixed Pickles - Git commit analyzer.

mod analysis;
mod branch;
mod commit;
mod config;
pub mod error;
mod git;
mod output;
mod validation;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use analysis::{AnalysisOutcome, analyze};
use clap::Parser;
use config::{ConfigFile, find_config_file};
use error::CLIError;
use git::Repository;
use output::print_results;
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::types::PyList;
use validation::{Severity, ValidationConfig};

pub use commit::Commit;
pub use validation::Validation;

#[derive(Parser, Debug)]
#[command(name = "mixed-pickles")]
#[command(about = "Lint Git commit messages")]
#[command(after_help = "CONFIGURATION:
    Settings can be specified in pyproject.toml under [tool.mixed-pickles]
    or in a dedicated .mixed-pickles.toml file.

    Example pyproject.toml:
        [tool.mixed-pickles]
        threshold = 50
        disable = [\"format\", \"reference\"]
        branch = [\"main\", \"develop\", \"release/*\"]

        [tool.mixed-pickles.severity]
        short = \"error\"
        wip = \"warning\"

    CLI arguments override configuration file settings.

BRANCH FILTERING:
    Use --branch to run validations only on specific branches.
    Supports glob patterns: *, ?, **

    Examples:
        --branch main                   # Only on main branch
        --branch main --branch develop  # On main or develop
        --branch \"feature/*\"            # Any feature branch
        --branch \"release/**\"           # Any nested release branch")]
pub struct GitCLI {
    #[arg(long)]
    pub path: Option<PathBuf>,
    #[arg(short, long)]
    pub limit: Option<usize>,
    /// Check commits reachable from TIP but not BASE, regardless of configured branches.
    #[arg(long, value_name = "BASE..TIP", conflicts_with = "branch")]
    pub range: Option<String>,
    #[arg(short, long)]
    pub threshold: Option<usize>,
    #[arg(short, long)]
    pub quiet: bool,
    #[arg(long, value_name = "VALIDATIONS")]
    pub error: Option<String>,
    #[arg(long, value_name = "VALIDATIONS")]
    pub warn: Option<String>,
    #[arg(long, value_name = "VALIDATIONS")]
    pub ignore: Option<String>,
    #[arg(long, value_name = "VALIDATIONS")]
    pub disable: Option<String>,
    /// Treat warnings as errors
    #[arg(long)]
    pub strict: bool,
    /// Do not treat warnings as errors, even if the configuration enables strict mode.
    #[arg(long, conflicts_with = "strict")]
    pub no_strict: bool,
    /// Path to a configuration file (default: discover a file in a parent directory)
    #[arg(long, value_name = "PATH", conflicts_with = "no_config")]
    pub config: Option<PathBuf>,
    /// Ignore configuration file
    #[arg(long)]
    pub no_config: bool,
    /// Only run validation on specified branches (supports glob patterns like "feature/*").
    /// Can be specified multiple times.
    #[arg(long, value_name = "PATTERN")]
    pub branch: Vec<String>,
}

impl GitCLI {
    /// Apply CLI argument overrides to an existing config.
    fn apply_cli_overrides(&self, config: &mut ValidationConfig) -> Result<(), CLIError> {
        if let Some(threshold) = self.threshold {
            config.threshold = threshold;
        }
        if let Some(ref disables) = self.disable {
            config
                .parse_and_disable(disables)
                .map_err(CLIError::InvalidValidation)?;
        }
        if let Some(ref errors) = self.error {
            config
                .parse_and_set(errors, Severity::Error)
                .map_err(CLIError::InvalidValidation)?;
        }
        if let Some(ref warnings) = self.warn {
            config
                .parse_and_set(warnings, Severity::Warning)
                .map_err(CLIError::InvalidValidation)?;
        }
        if let Some(ref ignores) = self.ignore {
            config
                .parse_and_set(ignores, Severity::Ignore)
                .map_err(CLIError::InvalidValidation)?;
        }
        if !self.branch.is_empty() {
            config.branches = self.branch.clone();
        }
        Ok(())
    }

    pub fn run(&self) -> Result<(), CLIError> {
        let path = self.path.as_deref().unwrap_or(Path::new("."));
        let file = if self.no_config {
            None
        } else if let Some(file) = &self.config {
            Some(ConfigFile::from_path(file.clone()))
        } else {
            find_config_file(path)
        };
        let mut config = ValidationConfig::load(file)?;
        self.apply_cli_overrides(&mut config)?;
        let strict = (self.strict || self.no_strict).then_some(self.strict);
        let outcome = analyze(path, self.limit, self.range.as_deref(), config, strict)?;
        report(outcome, path, self.quiet, true)
    }
}

pub fn commit_analyzer(
    path: Option<&PathBuf>,
    limit: Option<usize>,
    quiet: bool,
    strict: bool,
    config: &ValidationConfig,
) -> Result<(), CLIError> {
    let path = path.map_or(Path::new("."), PathBuf::as_path);
    let outcome = analyze(path, limit, None, config.clone(), Some(strict))?;
    report(outcome, path, quiet, false)
}

fn report(
    outcome: AnalysisOutcome,
    path: &Path,
    quiet: bool,
    show_skip: bool,
) -> Result<(), CLIError> {
    match outcome {
        AnalysisOutcome::Analyzed(report) => {
            if !quiet || report.has_findings() {
                print_results(&report, path);
            }
            report.check_status()
        }
        AnalysisOutcome::Skipped(reason) => {
            if show_skip && !quiet {
                eprintln!("Skipping validation: {reason}");
            }
            Ok(())
        }
    }
}

/// Fetch commits from a git repository.
///
/// Args:
///     path: Path to the repository (default: current directory)
///     limit: Maximum number of commits to fetch (default: all)
///
/// Returns:
///     List of Commit objects
///
/// Raises:
///     RuntimeError: If the path is invalid or git command fails
#[pyfunction]
#[pyo3(signature = (path=None, limit=None))]
fn fetch_commits(path: Option<String>, limit: Option<usize>) -> PyResult<Vec<Commit>> {
    let path = Path::new(path.as_deref().unwrap_or("."));
    let repo = Repository::open(path).map_err(runtime_error)?;
    match repo.selection(None).map_err(runtime_error)? {
        Some(selection) => repo.fetch(&selection, limit).map_err(runtime_error),
        None => Ok(Vec::new()),
    }
}

/// Analyze commits and find those which do not match pre-defined features.
///
/// Args:
///     path: Path to the repository (default: current directory)
///     limit: Number of commits to analyze (default: all)
///     quiet: Suppress output unless issues found (default: False)
///     strict: Override whether warnings are errors (default: use config)
///     config: ValidationConfig object for customizing validation behavior.
///             If None and use_config=True, discover a config file.
///     use_config: Whether to discover a config file (default: True).
///                 Ignored if config is provided.
///     range: Check BASE..TIP instead of HEAD. Overrides configured branches.
///
/// Returns:
///     None on success
///
/// Raises:
///     RuntimeError: If validation issues are found or other errors occur
#[pyfunction]
#[pyo3(signature = (path=None, limit=None, quiet=false, strict=None, config=None, use_config=true, range=None))]
fn analyze_commits(
    path: Option<String>,
    limit: Option<usize>,
    quiet: bool,
    strict: Option<bool>,
    config: Option<ValidationConfig>,
    use_config: bool,
    range: Option<String>,
) -> PyResult<()> {
    let path = Path::new(path.as_deref().unwrap_or("."));
    let config = match config {
        Some(config) => config,
        None => ValidationConfig::load(use_config.then(|| find_config_file(path)).flatten())
            .map_err(runtime_error)?,
    };
    let outcome = analyze(path, limit, range.as_deref(), config, strict).map_err(runtime_error)?;
    report(outcome, path, quiet, false).map_err(runtime_error)
}

fn runtime_error(error: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(error.to_string())
}

/// Python entrypoint used by the `mixed-pickles` console script.
#[pyfunction]
#[pyo3(signature = ())]
fn cli_entrypoint(py: Python<'_>) -> PyResult<i32> {
    // sys.argv excludes the interpreter and its options, even for script wrappers.
    let argv: Vec<OsString> = py.import("sys")?.getattr("argv")?.extract()?;
    let args = std::iter::once(OsString::from("mixed-pickles")).chain(argv.into_iter().skip(1));
    Ok(run_cli(args))
}

/// Run the CLI with process-style arguments, including the program name.
pub fn run_cli(argv: impl IntoIterator<Item = OsString>) -> i32 {
    let cli = match GitCLI::try_parse_from(argv) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return e.exit_code();
        }
    };

    if let Err(e) = cli.run() {
        match e {
            CLIError::ValidationFailed(_) => {}
            _ => eprintln!("Error: {}", e),
        }
        1
    } else {
        0
    }
}

#[pymodule]
fn mixed_pickles(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Commit>()?;
    m.add_class::<Validation>()?;
    m.add_class::<ValidationConfig>()?;
    m.add_class::<Severity>()?;
    m.add_function(wrap_pyfunction!(fetch_commits, m)?)?;
    m.add_function(wrap_pyfunction!(analyze_commits, m)?)?;
    m.add_function(wrap_pyfunction!(cli_entrypoint, m)?)?;
    let list = PyList::new(
        m.py(),
        [
            "cli_entrypoint",
            "analyze_commits",
            "fetch_commits",
            "Commit",
            "Severity",
            "Validation",
            "ValidationConfig",
        ],
    )?;
    m.add("__all__", list)?;
    Ok(())
}
