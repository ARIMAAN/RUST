use regex::{Regex, RegexBuilder};

use crate::config::Config;
use crate::error::GrepError;

// ─────────────────────────── Matcher ──────────────────────────────────────

/// Compiled pattern + match logic.
///
/// All decision-making about *how* to match (case, word boundaries, whole
/// lines, fixed strings, multiple patterns, inversion) lives here so the
/// rest of the codebase stays clean.
#[derive(Debug)]
pub struct Matcher {
    /// The compiled regular expression derived from the user's flags.
    pub regex: Regex,
    /// When `true` the sense of every match is inverted (like grep -v).
    pub invert: bool,
}

impl Matcher {
    // ── Constructor ────────────────────────────────────────────────────────

    /// Build a `Matcher` from the parsed CLI configuration.
    ///
    /// Steps
    /// 1. Collect every pattern (positional + `-e …` flags).
    /// 2. Escape each pattern when `-F` (fixed-strings) is set.
    /// 3. Wrap each pattern in `\b…\b` for `-w` (word-regexp).
    /// 4. Wrap each pattern in `^(?:…)$` for `-x` (line-regexp).
    /// 5. Join multiple patterns with `|`.
    /// 6. Compile with `(?i)` when `-i` (ignore-case) is set.
    pub fn new(config: &Config) -> Result<Self, GrepError> {
        // ── 1. gather patterns ─────────────────────────────────────────────
        let mut patterns: Vec<String> = config.regexp.clone();
        if let Some(ref p) = config.pattern {
            patterns.push(p.clone());
        }
        if patterns.is_empty() {
            return Err(GrepError::InvalidArgs("no pattern specified".to_string()));
        }

        // ── 2-4. transform each pattern ────────────────────────────────────
        let processed: Vec<String> = patterns
            .iter()
            .map(|p| {
                // Step 2 – escape special regex chars when -F is active
                let mut pat = if config.fixed_strings {
                    regex::escape(p)
                } else {
                    p.clone()
                };

                // Step 3 – whole-word boundaries
                if config.word_regexp {
                    pat = format!(r"\b(?:{})\b", pat);
                }

                // Step 4 – whole-line match
                if config.line_regexp {
                    pat = format!(r"^(?:{})$", pat);
                }

                pat
            })
            .collect();

        // ── 5. combine multiple patterns with alternation ──────────────────
        let combined = if processed.len() == 1 {
            processed[0].clone()
        } else {
            processed
                .iter()
                .map(|p| format!("(?:{})", p))
                .collect::<Vec<_>>()
                .join("|")
        };

        // ── 6. compile ─────────────────────────────────────────────────────
        let regex = RegexBuilder::new(&combined)
            .case_insensitive(config.ignore_case)
            .multi_line(false) // we feed one line at a time
            .build()?;

        Ok(Self {
            regex,
            invert: config.invert_match,
        })
    }

    // ── Public helpers ─────────────────────────────────────────────────────

    /// Returns `true` when the line should be *selected* (respects `-v`).
    #[inline]
    pub fn is_match(&self, line: &str) -> bool {
        let hit = self.regex.is_match(line);
        if self.invert {
            !hit
        } else {
            hit
        }
    }

    /// Returns every `(start, end)` byte range that the regex matches in
    /// `line`.  Always returns an empty `Vec` when the matcher is inverted,
    /// because there is nothing meaningful to highlight in that case.
    pub fn find_ranges(&self, line: &str) -> Vec<(usize, usize)> {
        if self.invert {
            return Vec::new();
        }
        self.regex
            .find_iter(line)
            .map(|m| (m.start(), m.end()))
            .collect()
    }

    /// Convenience: returns the pattern string as it was compiled (useful
    /// for diagnostics / `--debug` style output).
    pub fn pattern_str(&self) -> &str {
        self.regex.as_str()
    }
}

// ─────────────────────────────── tests ────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use clap::Parser;

    fn cfg(args: &[&str]) -> Config {
        // prepend a fake binary name so clap is happy
        let mut full = vec!["rgrep"];
        full.extend_from_slice(args);
        Config::parse_from(full)
    }

    // ── basic matching ─────────────────────────────────────────────────────

    #[test]
    fn simple_match() {
        let m = Matcher::new(&cfg(&["hello", "dummy"])).unwrap();
        assert!(m.is_match("say hello world"));
        assert!(!m.is_match("say goodbye world"));
    }

    #[test]
    fn case_sensitive_by_default() {
        let m = Matcher::new(&cfg(&["Hello", "dummy"])).unwrap();
        assert!(!m.is_match("say hello world")); // lowercase → no match
    }

    #[test]
    fn ignore_case_flag() {
        let m = Matcher::new(&cfg(&["-i", "Hello", "dummy"])).unwrap();
        assert!(m.is_match("say hello world"));
        assert!(m.is_match("say HELLO world"));
    }

    // ── invert match ───────────────────────────────────────────────────────

    #[test]
    fn invert_match() {
        let m = Matcher::new(&cfg(&["-v", "hello", "dummy"])).unwrap();
        assert!(!m.is_match("say hello world")); // would normally match
        assert!(m.is_match("no greeting here")); // would normally not match
    }

    #[test]
    fn invert_returns_empty_ranges() {
        let m = Matcher::new(&cfg(&["-v", "hello", "dummy"])).unwrap();
        // Even on a line that doesn't contain "hello", find_ranges is empty
        assert_eq!(m.find_ranges("no greeting here"), vec![]);
    }

    // ── fixed strings ──────────────────────────────────────────────────────

    #[test]
    fn fixed_strings_escapes_regex_chars() {
        // '.' is a regex wildcard; with -F it must be treated as a literal dot
        let m = Matcher::new(&cfg(&["-F", "3.14", "dummy"])).unwrap();
        assert!(m.is_match("pi is approximately 3.14"));
        assert!(!m.is_match("pi is approximately 3X14")); // dot not a wildcard
    }

    // ── word regexp ────────────────────────────────────────────────────────

    #[test]
    fn word_regexp_whole_word_only() {
        let m = Matcher::new(&cfg(&["-w", "cat", "dummy"])).unwrap();
        assert!(m.is_match("the cat sat"));
        assert!(!m.is_match("the catfish sat")); // 'cat' is not a whole word here
        assert!(!m.is_match("concatenate"));
    }

    // ── line regexp ────────────────────────────────────────────────────────

    #[test]
    fn line_regexp_full_line_only() {
        let m = Matcher::new(&cfg(&["-x", "exact", "dummy"])).unwrap();
        assert!(m.is_match("exact"));
        assert!(!m.is_match("not exact")); // extra chars → no match
        assert!(!m.is_match("exactly"));
    }

    // ── multiple patterns ──────────────────────────────────────────────────

    #[test]
    fn multiple_patterns_via_e_flag() {
        let m = Matcher::new(&cfg(&["-e", "foo", "-e", "bar", "dummy"])).unwrap();
        assert!(m.is_match("I like foo"));
        assert!(m.is_match("I like bar"));
        assert!(!m.is_match("I like baz"));
    }

    #[test]
    fn positional_plus_e_flag() {
        let m = Matcher::new(&cfg(&["-e", "foo", "bar", "dummy"])).unwrap();
        assert!(m.is_match("foo here"));
        assert!(m.is_match("bar here"));
    }

    // ── find_ranges ────────────────────────────────────────────────────────

    #[test]
    fn find_ranges_returns_correct_byte_offsets() {
        let m = Matcher::new(&cfg(&["ab", "dummy"])).unwrap();
        let line = "xabxabx";
        let ranges = m.find_ranges(line);
        assert_eq!(ranges, vec![(1, 3), (4, 6)]);
    }

    #[test]
    fn find_ranges_empty_when_no_match() {
        let m = Matcher::new(&cfg(&["zzz", "dummy"])).unwrap();
        assert_eq!(m.find_ranges("hello world"), vec![]);
    }
}
