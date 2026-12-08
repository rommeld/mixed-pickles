//! Output formatting.

use std::path::Path;

use crate::{analysis::AnalysisReport, validation::Severity};

fn severity_prefix(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "✗",
        Severity::Warning => "⚠",
        Severity::Info => "ℹ",
        Severity::Ignore => "",
    }
}

fn pluralize(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("{} {}", count, singular)
    } else {
        format!("{} {}", count, plural)
    }
}

fn sanitize_for_terminal(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .collect()
}

pub fn print_results(report: &AnalysisReport, path: &Path) {
    let analyzed_count = report.analyzed_count();
    if analyzed_count == 0 {
        println!(
            "{}",
            if report.total_commits != 0 {
                "No commits analyzed."
            } else if report.has_range {
                "No commits found in range."
            } else {
                "No commits found in repository."
            }
        );
        return;
    }
    let results = report.results();
    let issues = results.len();
    if issues == 0 {
        println!("Commit messages are adequately executed.");
        return;
    }

    let path_display = sanitize_for_terminal(&path.to_string_lossy());
    println!(
        "Analyzed {} of {} total in {} (threshold: {} chars)\n",
        pluralize(analyzed_count, "commit", "commits"),
        report.total_commits,
        path_display,
        report.threshold
    );

    let mut total_errors = 0;
    let mut total_warnings = 0;
    for result in results {
        println!(
            "Commit {} by {} <{}>",
            sanitize_for_terminal(result.commit.hash()),
            sanitize_for_terminal(result.commit.author_name()),
            sanitize_for_terminal(result.commit.author_email())
        );
        let subject = result.commit.subject();
        let safe_subject = sanitize_for_terminal(subject);
        println!("  Subject: \"{}\"", safe_subject);
        for finding in result.findings {
            match finding.severity {
                Severity::Error => total_errors += 1,
                Severity::Warning => total_warnings += 1,
                _ => {}
            }
            println!(
                "  {} {}",
                severity_prefix(finding.severity),
                finding.validation
            );
            let suggestion = finding.validation.suggest(subject);
            let safe_suggestion = sanitize_for_terminal(&suggestion);
            println!("    → {}", safe_suggestion);
        }
        println!();
    }

    println!(
        "Summary: {} with issues ({}, {})",
        pluralize(issues, "commit", "commits"),
        pluralize(total_errors, "error", "errors"),
        pluralize(total_warnings, "warning", "warnings")
    );
}
