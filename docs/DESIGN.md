# DESIGN

## Context
Mixed Pickles validates git commit messages from CLI and Python APIs.

## Decision
The Rust CLI and PyO3 bindings use the same analysis function. It returns findings or a reason for skipping a branch. Git or configuration failures return an error instead. The callers decide how to display the outcome.

The Git adapter resolves the commit range before fetching and preserves empty fields in the NUL-delimited response. An explicit range takes precedence over branch filters so that detached CI checkouts can check the intended commits. Validation rules run independently. Strict mode promotes warnings before the callers render or count failures.

## Trade-offs
Rust-first design improves performance and correctness, but increases FFI complexity for Python consumers.

## Consequences
The CLI exit status and Python exception agree on which commits fail. The release workflow calls the PyPI workflow explicitly and supplies the new tag so the test and build jobs use the release commit.
