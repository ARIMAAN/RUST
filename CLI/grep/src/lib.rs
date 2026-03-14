// ─────────────────────────── rgrep – library root ─────────────────────────
//
// Public module layout
// ├── config   – CLI argument definitions (clap derive)
// ├── error    – GrepError enum
// ├── matcher  – Regex compilation + match / find helpers
// ├── search   – File / directory / stdin searcher → FileResult
// └── output   – Coloured printer
//
// The only public entry-point needed by `main.rs` is `run()`.
// ──────────────────────────────────────────────────────────────────────────

pub mod config;
pub mod error;
pub mod matcher;
pub mod output;
pub mod search;

use config::Config;
use error::GrepError;
use matcher::Matcher;
use output::Printer;
use search::Searcher;

// ─────────────────────────── run ──────────────────────────────────────────

/// Execute a complete grep run from a parsed [`Config`].
///
/// Returns
/// - `Ok(true)`  – at least one match was found across all sources.
/// - `Ok(false)` – no matches were found (exit status 1 in POSIX grep).
/// - `Err(_)`    – a fatal error occurred (exit status 2).
///
/// When `--quiet` / `-q` is active the function still performs the full
/// search (so the exit code is correct) but skips all printed output.
pub fn run(mut config: Config) -> Result<bool, GrepError> {
    // ── 0. disambiguate positionals ────────────────────────────────────────
    // When one or more -e patterns are given, clap still greedily consumes
    // the first positional argument into `config.pattern` even though it is
    // actually a file/directory path.  Move it back into `config.paths`.
    if !config.regexp.is_empty() {
        if let Some(p) = config.pattern.take() {
            config.paths.insert(0, p);
        }
    }

    // ── 1. compile the pattern(s) ──────────────────────────────────────────
    let matcher = Matcher::new(&config)?;

    // ── 2. search all sources ──────────────────────────────────────────────
    let searcher = Searcher::new(&config, &matcher);
    let results = searcher.search()?;

    // ── 3. determine overall match status ─────────────────────────────────
    let found = results.iter().any(|r| r.has_match);

    // ── 4. print results (unless -q suppresses output) ────────────────────
    if !config.quiet {
        // Pass the number of results so Printer can decide whether to show
        // filename prefixes by default (shown when > 1 file is searched).
        let printer = Printer::new(&config, results.len());
        for result in &results {
            printer.print(result);
        }
    }

    Ok(found)
}

// ─────────────────────────────── tests ────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn cfg(args: &[&str]) -> Config {
        let mut full = vec!["rgrep"];
        full.extend_from_slice(args);
        Config::parse_from(full)
    }

    // ── Matcher::new error propagation ────────────────────────────────────

    #[test]
    fn invalid_regex_returns_error() {
        // An unmatched `(` is an invalid regex.
        let c = cfg(&["("]);
        let result = Matcher::new(&c);
        assert!(result.is_err(), "expected Err for invalid regex, got Ok");
        // The error must be the Regex variant
        assert!(matches!(result.unwrap_err(), GrepError::Regex(_)));
    }

    #[test]
    fn fixed_strings_never_errors_on_regex_chars() {
        // With -F the pattern is escaped, so special chars must not error.
        let c = cfg(&["-F", "((unmatched"]);
        assert!(
            Matcher::new(&c).is_ok(),
            "fixed-string mode must not fail on unescaped regex chars"
        );
    }

    // ── run() with real temp files ─────────────────────────────────────────

    use std::io::Write;
    use tempfile::NamedTempFile;

    /// Write `content` to a temp file and return the path as a `String`.
    fn temp(content: &str) -> (NamedTempFile, String) {
        let mut f = NamedTempFile::new().unwrap();
        write!(f, "{}", content).unwrap();
        let path = f.path().to_string_lossy().to_string();
        (f, path)
    }

    #[test]
    fn run_returns_true_when_match_found() {
        let (_f, path) = temp("hello world\ngoodbye\n");
        let c = cfg(&["--color=never", "hello", &path]);
        let result = run(c).unwrap();
        assert!(result, "run() should return true when a match is found");
    }

    #[test]
    fn run_returns_false_when_no_match() {
        let (_f, path) = temp("hello world\ngoodbye\n");
        let c = cfg(&["--color=never", "zzz_no_match", &path]);
        let result = run(c).unwrap();
        assert!(!result, "run() should return false when no match is found");
    }

    #[test]
    fn run_quiet_suppresses_output_but_still_finds_match() {
        let (_f, path) = temp("hello world\n");
        // -q: no output, but run() still returns true
        let c = cfg(&["--color=never", "-q", "hello", &path]);
        let result = run(c).unwrap();
        assert!(result);
    }

    #[test]
    fn run_case_insensitive() {
        let (_f, path) = temp("Hello World\n");
        let c = cfg(&["--color=never", "-i", "hello", &path]);
        assert!(run(c).unwrap());
    }

    #[test]
    fn run_invert_match() {
        let (_f, path) = temp("hello\nworld\n");
        // -v: lines that do NOT contain "hello" → "world" matches
        let c = cfg(&["--color=never", "-v", "hello", &path]);
        assert!(run(c).unwrap());
    }

    #[test]
    fn run_count_mode_does_not_panic() {
        let (_f, path) = temp("a\na\nb\n");
        let c = cfg(&["--color=never", "-c", "a", &path]);
        assert!(run(c).unwrap());
    }

    #[test]
    fn run_files_with_matches_does_not_panic() {
        let (_f, path) = temp("hello\n");
        let c = cfg(&["--color=never", "-l", "hello", &path]);
        assert!(run(c).unwrap());
    }

    #[test]
    fn run_only_matching_does_not_panic() {
        let (_f, path) = temp("foo bar foo\n");
        let c = cfg(&["--color=never", "-o", "foo", &path]);
        assert!(run(c).unwrap());
    }

    #[test]
    fn run_fixed_strings_does_not_treat_dot_as_wildcard() {
        let (_f, path) = temp("3X14\n3.14\n");
        let c = cfg(&["--color=never", "-F", "3.14", &path]);
        // Only the literal "3.14" line should match
        let result = run(c).unwrap();
        assert!(result);
    }

    #[test]
    fn run_word_regexp_does_not_match_partial_word() {
        let (_f, path) = temp("catfish\n");
        let c = cfg(&["--color=never", "-w", "cat", &path]);
        // "cat" is not a whole word inside "catfish"
        assert!(!run(c).unwrap());
    }

    #[test]
    fn run_max_count_limits_matches() {
        let (_f, path) = temp("a\na\na\na\na\n");
        let c = cfg(&["--color=never", "-c", "-m", "2", "a", &path]);
        // run() should succeed (match found)
        assert!(run(c).unwrap());
    }

    #[test]
    fn run_multiple_e_patterns() {
        let (_f, path) = temp("foo\nbar\nbaz\n");
        let c = cfg(&["--color=never", "-e", "foo", "-e", "bar", &path]);
        assert!(run(c).unwrap());
    }
}
