# Mixed Pickles

A fast git commit message linter written in Rust. Validates commit messages against best practices and provides actionable suggestions.

## Installation

### Python (Recommended)

```bash
pip install mixed-pickles
```

Or with [uv](https://github.com/astral-sh/uv):

```bash
uv pip install mixed-pickles
```

### Rust

```bash
cargo install mixed-pickles
```

Or build from source:

```bash
git clone https://github.com/rommeld/mixed-pickles.git
cd mixed-pickles
cargo build --release
```

## What It Checks

| Validation         | Default Severity | Description                                  |
| ------------------ | ---------------- | -------------------------------------------- |
| `WipCommit`        | Error            | WIP markers, fixup!, squash!                 |
| `ShortCommit`      | Warning          | Messages below threshold (default: 30 chars) |
| `NonImperative`    | Warning          | Non-imperative mood ("Added" vs "Add")       |
| `VagueLanguage`    | Warning          | Generic phrases ("fix bug", "update code")   |
| `MissingReference` | Info             | No issue reference (#123, PROJ-456)          |
| `InvalidFormat`    | Info             | Not following conventional commits           |

## Usage

### CLI

```bash
# Analyze all commits in current repo
mixed-pickles

# Analyze last 10 commits
mixed-pickles --limit 10

# Analyze commits on HEAD that are not on origin/main
mixed-pickles --range origin/main..HEAD

# Analyze specific repo
mixed-pickles --path /path/to/repo

# Strict mode (warnings become errors)
mixed-pickles --strict

# Customize severity
mixed-pickles --error short,vague --ignore ref

# Quiet mode (output only on issues)
mixed-pickles --quiet

# Run only on specific branches (supports glob patterns)
mixed-pickles --branch main --branch develop
mixed-pickles --branch "feature/*" --branch "release/**"
```

### Python API

```python
import mixed_pickles

# Basic analysis - auto-loads pyproject.toml config
mixed_pickles.analyze_commits()

# Analyze with options
mixed_pickles.analyze_commits(
    path=".",           # Repository path
    limit=10,           # Number of commits
    quiet=True,         # Suppress output unless issues
    strict=True         # Treat warnings as errors
)

# Disable auto-loading of config file
mixed_pickles.analyze_commits(use_config=False)

# Load config from pyproject.toml or .mixed-pickles.toml
config = mixed_pickles.ValidationConfig.discover()
config = mixed_pickles.ValidationConfig.discover("/path/to/project")

# Load config from specific file
config = mixed_pickles.ValidationConfig.from_file("pyproject.toml")
config = mixed_pickles.ValidationConfig.from_file(".mixed-pickles.toml")

# Manual configuration
config = mixed_pickles.ValidationConfig(
    threshold=50,                    # Minimum message length
    require_issue_ref=False,         # Disable issue reference check
    require_conventional_format=False,
    check_vague_language=True,
    check_wip=True,
    check_imperative=True,
    branches=["main", "develop"]     # Only validate on these branches
)
mixed_pickles.analyze_commits(config=config)

# Branch filtering with glob patterns
config = mixed_pickles.ValidationConfig(
    branches=["main", "release/*", "hotfix/**"]
)
mixed_pickles.analyze_commits(config=config)

# Adjust severity levels
config = mixed_pickles.ValidationConfig()
config.set_severity(
    mixed_pickles.Validation.MissingReference,
    mixed_pickles.Severity.Error
)
config.set_severity(
    mixed_pickles.Validation.ShortCommit,
    mixed_pickles.Severity.Ignore
)
mixed_pickles.analyze_commits(config=config)

# Fetch commits for custom processing
commits = mixed_pickles.fetch_commits(limit=5)
for commit in commits:
    print(f"{commit.hash[:7]}: {commit.subject}")

# Check a range even when HEAD is detached
mixed_pickles.analyze_commits(range="origin/main..HEAD")
```

### Pre-commit Hook

Add to your `.pre-commit-config.yaml`:

```yaml
repos:
  - repo: local
    hooks:
      - id: mixed-pickles
        name: Validate commit messages
        entry: >-
          sh -c 'if [ -n "$PRE_COMMIT_FROM_REF" ] && [ -n "$PRE_COMMIT_TO_REF" ]; then
          exec mixed-pickles --range "$PRE_COMMIT_FROM_REF..$PRE_COMMIT_TO_REF";
          else exec mixed-pickles; fi'
        language: python
        additional_dependencies: [mixed-pickles]
        always_run: true
        pass_filenames: false
        stages: [pre-push]
```

Install the hook with `pre-commit install --hook-type pre-push`. When pre-commit supplies both refs, the hook checks that range. When it supplies neither, such as a push of the entire history, the hook checks the current checkout using the configured branch filters.

### CI/CD Integration

#### GitHub Actions

Add to your workflow (`.github/workflows/lint-commits.yml`):

```yaml
name: Lint Commits

on:
  pull_request:
    branches: [main, develop]

jobs:
  lint-commits:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0
          ref: ${{ github.event.pull_request.head.sha }}
      - run: pip install mixed-pickles
      - run: mixed-pickles --strict --quiet --range "$BASE..$TIP"
        env:
          BASE: ${{ github.event.pull_request.base.sha }}
          TIP: ${{ github.event.pull_request.head.sha }}
```

#### GitLab CI

Add to your `.gitlab-ci.yml`:

```yaml
lint-commits:
  stage: lint
  image: python:3.12
  variables:
    GIT_DEPTH: "0"
  before_script:
    - pip install mixed-pickles
  script:
    - mixed-pickles --strict --quiet --range "$CI_MERGE_REQUEST_DIFF_BASE_SHA..${CI_MERGE_REQUEST_SOURCE_BRANCH_SHA:-$CI_COMMIT_SHA}"
  rules:
    - if: $CI_MERGE_REQUEST_TARGET_BRANCH_NAME == "main"
    - if: $CI_MERGE_REQUEST_TARGET_BRANCH_NAME == "develop"
```

## CLI Options

| Option             | Description                                  |
| ------------------ | -------------------------------------------- |
| `--path <PATH>`    | Repository path (default: current directory) |
| `--limit <N>`      | Max commits to analyze                       |
| `--range <BASE..TIP>` | Check commits reachable from `TIP` but not `BASE`. Overrides configured branches. |
| `--threshold <N>`  | Minimum message length (default: 30)         |
| `--branch <PATTERN>` | Only validate on matching branches (repeatable, supports globs) |
| `--quiet`, `-q`    | Suppress output unless issues found          |
| `--strict`         | Treat warnings as errors                     |
| `--no-strict`      | Treat warnings as warnings, even if the config enables strict mode |
| `--error <LIST>`   | Validations to treat as errors               |
| `--warn <LIST>`    | Validations to treat as warnings             |
| `--ignore <LIST>`  | Validations to skip reporting                |
| `--disable <LIST>` | Validations to disable entirely              |
| `--config <PATH>`  | Path to configuration file                   |
| `--no-config`      | Ignore configuration file                    |

Validation aliases for CLI: `short`, `ref`, `format`, `vague`, `wip`, `imperative`

Both endpoints of `--range` must resolve to commits in the local repository. You cannot combine `--range` with `--branch`.

## Configuration

Configure mixed-pickles via `pyproject.toml` for project-specific settings:

```toml
[tool.mixed-pickles]
# Minimum commit message length (default: 30)
threshold = 50

# Treat warnings as errors (default: false)
strict = true

# Only validate on specific branches (supports glob patterns)
# Empty = validate on all branches (default)
branch = ["main", "develop", "release/*"]

# Disable specific validations entirely
disable = ["reference", "format"]

# Override severity levels
[tool.mixed-pickles.severity]
wip = "error"          # Block on WIP commits (default)
short = "warning"      # Warn but allow (default)
vague = "ignore"       # Don't report
reference = "info"     # Informational only (default)
```

Or use a dedicated `.mixed-pickles.toml` file (takes precedence over `pyproject.toml`):

```toml
threshold = 50
branch = ["main", "develop"]
disable = ["format"]

[severity]
short = "error"
```

### Configuration Precedence

Settings are applied in this order (later overrides earlier):

1. **Defaults** - Built-in default values
2. **Config file** - `pyproject.toml` or `.mixed-pickles.toml`
3. **CLI arguments** - Command-line flags

An explicit `--config` path must point to a readable configuration file. In Python, `strict=True` or `strict=False` overrides the supplied or discovered config. Omit `strict` to use the config value.

### Available Validations

Use the same names and aliases in CLI flags, the `disable` list, and the `severity` table.

| Name | Aliases | Default | Description |
|------|---------|---------|-------------|
| `short` | `short-commit` | warning | Message below threshold |
| `wip` | `wip-commit` | error | WIP/fixup/squash markers |
| `reference` | `ref`, `missing-reference` | info | Missing issue reference |
| `format` | `invalid-format` | info | Not conventional commits |
| `vague` | `vague-language` | warning | Generic descriptions |
| `imperative` | `non-imperative` | warning | Past/continuous tense |

## Severity Levels

- **Error**: Fails the check (exit code 1)
- **Warning**: Reported but passes (fails with `--strict`)
- **Info**: Informational only
- **Ignore**: Tracked but not reported

## Branch Filtering

Run validations only on specific branches. Useful for CI/CD pipelines where you want strict rules on `main`/`develop` but flexibility on feature branches.

### Glob Patterns

| Pattern | Matches | Does Not Match |
|---------|---------|----------------|
| `main` | `main` | `main-v2`, `feature/main` |
| `feature/*` | `feature/login`, `feature/auth` | `feature/user/profile` |
| `release/**` | `release/v1`, `release/v1/hotfix` | `releases/v1` |
| `*-stable` | `v1-stable`, `prod-stable` | `stable`, `v1-stable-2` |
| `release-?` | `release-1`, `release-2` | `release-10` |

### Behavior

- **Empty `branch`**: Validates on all branches (default)
- **Detached HEAD**: Validation is skipped when branch filters are configured. Use `--range` to run regardless of those filters.
- **Non-matching branch**: Validation is skipped (exits successfully)

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidelines.
