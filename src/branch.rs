//! Branch glob matching.

use regex::Regex;

use crate::error::CLIError;

/// Check if a branch name matches any of the given patterns.
/// Supports glob patterns like "feature/*", "release-*", etc.
/// Returns true if patterns is empty (matches all branches).
pub fn matches_any_pattern(branch: &str, patterns: &[String]) -> Result<bool, CLIError> {
    let mut matched = patterns.is_empty();
    for pattern in patterns {
        matched |= glob_match(pattern, branch)?;
    }
    Ok(matched)
}

/// Check if a branch name matches a glob pattern.
/// Supports:
/// - Exact match: "main" matches "main"
/// - Single wildcard: "feature/*" matches "feature/login" (not "feature/a/b")
/// - Double wildcard: "feature/**" matches "feature/a/b/c"
/// - Single char: "release-?" matches "release-1"
fn glob_match(pattern: &str, text: &str) -> Result<bool, CLIError> {
    let mut regex = String::from(r"\A");
    let mut tokens = pattern.char_indices().peekable();
    while let Some((start, token)) = tokens.next() {
        match token {
            '*' if tokens.next_if(|&(_, c)| c == '*').is_some() => regex.push_str(".*"),
            '*' => regex.push_str("[^/]*"),
            '?' => regex.push_str("[^/]"),
            _ => regex.push_str(&regex::escape(&pattern[start..start + token.len_utf8()])),
        }
    }
    regex.push_str(r"\z");
    Regex::new(&regex)
        .map(|regex| regex.is_match(text))
        .map_err(CLIError::BranchPattern)
}

#[cfg(test)]
mod tests {
    mod glob_match_tests {
        fn glob_match(pattern: &str, text: &str) -> bool {
            crate::branch::glob_match(pattern, text).unwrap()
        }

        #[test]
        fn exact_match() {
            assert!(glob_match("main", "main"));
            assert!(glob_match("develop", "develop"));
            assert!(!glob_match("main", "develop"));
            assert!(!glob_match("main", "main2"));
        }

        #[test]
        fn single_wildcard_suffix() {
            assert!(glob_match("feature/*", "feature/login"));
            assert!(glob_match("feature/*", "feature/auth"));
            assert!(glob_match("feature/*", "feature/x"));
            assert!(!glob_match("feature/*", "feature/a/b"));
            assert!(!glob_match("feature/*", "release/1.0"));
        }

        #[test]
        fn single_wildcard_prefix() {
            assert!(glob_match("*/main", "origin/main"));
            assert!(glob_match("*-123", "hotfix-123"));
            assert!(!glob_match("*-123", "hotfix-456"));
        }

        #[test]
        fn single_wildcard_middle() {
            assert!(glob_match("release/*/final", "release/v1/final"));
            assert!(!glob_match("release/*/final", "release/v1/v2/final"));
        }

        #[test]
        fn double_wildcard() {
            assert!(glob_match("feature/**", "feature/user/login"));
            assert!(glob_match("feature/**", "feature/deep/nested/path"));
            assert!(glob_match("feature/**", "feature/x"));
            assert!(!glob_match("feature/**", "release/1.0"));
        }

        #[test]
        fn double_wildcard_middle() {
            assert!(glob_match("**/main", "origin/main"));
            assert!(glob_match("**/main", "upstream/origin/main"));
        }

        #[test]
        fn single_char_wildcard() {
            assert!(glob_match("release-?", "release-1"));
            assert!(glob_match("release-?", "release-2"));
            assert!(!glob_match("release-?", "release-10"));
            assert!(!glob_match("release-?", "release-"));
        }

        #[test]
        fn question_mark_not_slash() {
            assert!(!glob_match("a?b", "a/b"));
        }

        #[test]
        fn empty_pattern() {
            assert!(glob_match("", ""));
            assert!(!glob_match("", "main"));
        }

        #[test]
        fn star_only() {
            assert!(glob_match("*", "main"));
            assert!(glob_match("*", "x"));
            assert!(!glob_match("*", "a/b"));
        }

        #[test]
        fn double_star_only() {
            assert!(glob_match("**", "main"));
            assert!(glob_match("**", "a/b/c"));
        }

        #[test]
        fn complex_patterns() {
            assert!(glob_match("release/*-rc?", "release/v1-rc1"));
            assert!(glob_match("release/*-rc?", "release/v2-rc2"));
            assert!(!glob_match("release/*-rc?", "release/v1-rc10"));
        }
    }

    mod matches_any_pattern_tests {
        fn matches_any_pattern(branch: &str, patterns: &[String]) -> bool {
            crate::branch::matches_any_pattern(branch, patterns).unwrap()
        }

        #[test]
        fn empty_patterns_matches_all() {
            assert!(matches_any_pattern("main", &[]));
            assert!(matches_any_pattern("feature/login", &[]));
        }

        #[test]
        fn matches_first_pattern() {
            let patterns = vec!["main".to_string(), "develop".to_string()];
            assert!(matches_any_pattern("main", &patterns));
        }

        #[test]
        fn matches_second_pattern() {
            let patterns = vec!["main".to_string(), "develop".to_string()];
            assert!(matches_any_pattern("develop", &patterns));
        }

        #[test]
        fn matches_glob_pattern() {
            let patterns = vec![
                "main".to_string(),
                "develop".to_string(),
                "feature/*".to_string(),
            ];
            assert!(matches_any_pattern("feature/login", &patterns));
        }

        #[test]
        fn no_match() {
            let patterns = vec!["main".to_string(), "develop".to_string()];
            assert!(!matches_any_pattern("feature/login", &patterns));
        }
    }
}
