use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead};
use std::path::Path;

use glob::Pattern;
use walkdir::WalkDir;

use crate::config::Config;
use crate::error::GrepError;
use crate::matcher::Matcher;

// ─────────────────────────── result types ─────────────────────────────────

/// A single line that matched the pattern.
#[derive(Debug, Clone)]
pub struct MatchedLine {
    /// 1-based line number inside the file.
    pub line_no: usize,
    /// Full text of the line (no trailing newline).
    pub content: String,
    /// Byte ranges `(start, end)` of every regex hit within `content`.
    /// Empty when the matcher is inverted.
    pub match_ranges: Vec<(usize, usize)>,
}

/// One item in the ordered output for a single file.
#[derive(Debug, Clone)]
pub enum OutputLine {
    /// A line that matched the pattern.
    Match(MatchedLine),
    /// A context line that was included because of -A / -B / -C.
    Context { line_no: usize, content: String },
    /// The `--` separator printed between non-contiguous context blocks.
    Separator,
}

/// All output produced for one file (or stdin).
#[derive(Debug)]
pub struct FileResult {
    /// Display name for the source.
    /// `None` only when reading from stdin without an explicit path argument.
    pub filename: Option<String>,
    /// Ordered lines to be printed (matches, context, separators).
    pub output_lines: Vec<OutputLine>,
    /// Total number of lines that matched (before `--max-count` truncation
    /// this is the actual count *up to* the max, consistent with real grep).
    pub match_count: usize,
    /// `true` when at least one line matched.
    pub has_match: bool,
}

// ─────────────────────────────── searcher ─────────────────────────────────

/// Drives the search across all requested sources.
pub struct Searcher<'a> {
    config: &'a Config,
    matcher: &'a Matcher,
}

impl<'a> Searcher<'a> {
    pub fn new(config: &'a Config, matcher: &'a Matcher) -> Self {
        Self { config, matcher }
    }

    // ── top-level entry point ──────────────────────────────────────────────

    /// Run the search and return one `FileResult` per source.
    pub fn search(&self) -> Result<Vec<FileResult>, GrepError> {
        if self.config.paths.is_empty() {
            // No path arguments → read from standard input.
            let lines = read_stdin()?;
            return Ok(vec![self.search_lines(lines, None)]);
        }

        let mut results: Vec<FileResult> = Vec::new();

        for path_str in &self.config.paths {
            let path = Path::new(path_str);

            if path.is_dir() {
                if self.config.recursive {
                    self.walk_dir(path, &mut results);
                } else {
                    eprintln!(
                        "rgrep: {}: Is a directory (use -r to search recursively)",
                        path_str
                    );
                }
            } else {
                if self.should_include(path) {
                    match self.search_file(path) {
                        Ok(r) => results.push(r),
                        Err(e) => eprintln!("rgrep: {}: {}", path_str, e),
                    }
                }
            }
        }

        Ok(results)
    }

    // ── directory walking ──────────────────────────────────────────────────

    fn walk_dir(&self, root: &Path, results: &mut Vec<FileResult>) {
        for entry in WalkDir::new(root).follow_links(true).sort_by_file_name() {
            match entry {
                Err(e) => eprintln!("rgrep: {}", e),
                Ok(e) if e.file_type().is_file() => {
                    let p = e.path();
                    if self.should_include(p) {
                        match self.search_file(p) {
                            Ok(r) => results.push(r),
                            Err(err) => eprintln!("rgrep: {}: {}", p.display(), err),
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // ── file inclusion guard ───────────────────────────────────────────────

    /// Returns `false` when a file must be skipped because of `--include` /
    /// `--exclude` glob filters.
    fn should_include(&self, path: &Path) -> bool {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

        // --include: the file must match the glob to be searched
        if let Some(ref glob) = self.config.include {
            match Pattern::new(glob) {
                Ok(pat) => {
                    if !pat.matches(name) {
                        return false;
                    }
                }
                Err(e) => {
                    eprintln!("rgrep: invalid --include pattern '{}': {}", glob, e);
                    return false;
                }
            }
        }

        // --exclude: skip the file when it matches the glob
        if let Some(ref glob) = self.config.exclude {
            match Pattern::new(glob) {
                Ok(pat) => {
                    if pat.matches(name) {
                        return false;
                    }
                }
                Err(e) => {
                    eprintln!("rgrep: invalid --exclude pattern '{}': {}", glob, e);
                }
            }
        }

        true
    }

    // ── single-file search ─────────────────────────────────────────────────

    fn search_file(&self, path: &Path) -> Result<FileResult, GrepError> {
        // We read the whole file at once; this keeps the borrow-checker happy
        // and is fast enough for grep-sized workloads.
        let raw = fs::read_to_string(path)?;
        let lines: Vec<String> = raw.lines().map(String::from).collect();
        let filename = Some(path.display().to_string());
        Ok(self.search_lines(lines, filename))
    }

    // ── core line-by-line search ───────────────────────────────────────────

    /// The heart of the searcher.  Given a `Vec<String>` of lines and an
    /// optional display name, produce a `FileResult`.
    fn search_lines(&self, lines: Vec<String>, filename: Option<String>) -> FileResult {
        // ── resolve context widths ─────────────────────────────────────────
        // -C sets both before and after; -A / -B override individually.
        let ctx = self.config.context.unwrap_or(0);
        let before = self.config.before_context.unwrap_or(ctx);
        let after = self.config.after_context.unwrap_or(ctx);

        // ── pass 1: find matching line indices ─────────────────────────────
        let mut match_count = 0usize;
        let mut match_set = HashSet::<usize>::new();
        let mut match_order: Vec<usize> = Vec::new();

        for (i, line) in lines.iter().enumerate() {
            if self.matcher.is_match(line) {
                match_set.insert(i);
                match_order.push(i);
                match_count += 1;

                if let Some(max) = self.config.max_count {
                    if match_count >= max {
                        break;
                    }
                }
            }
        }

        let has_match = !match_order.is_empty();

        // ── pass 2: build contiguous context ranges ────────────────────────
        // Each range is a `[start, end)` window that should be printed as one
        // unbroken block.  Overlapping / adjacent ranges are merged.
        let mut ranges: Vec<(usize, usize)> = Vec::new();

        for &m in &match_order {
            let start = m.saturating_sub(before);
            let end = (m + after + 1).min(lines.len());

            match ranges.last_mut() {
                Some(last) if start <= last.1 => {
                    // Extend the current block to cover this match's window.
                    last.1 = last.1.max(end);
                }
                _ => {
                    ranges.push((start, end));
                }
            }
        }

        // ── pass 3: assemble OutputLine list ──────────────────────────────
        let use_context = before > 0 || after > 0;
        let mut output_lines: Vec<OutputLine> = Vec::new();

        for (block_idx, &(start, end)) in ranges.iter().enumerate() {
            // Insert a `--` separator between non-contiguous blocks.
            if block_idx > 0 && use_context {
                output_lines.push(OutputLine::Separator);
            }

            for i in start..end {
                if match_set.contains(&i) {
                    let match_ranges = self.matcher.find_ranges(&lines[i]);
                    output_lines.push(OutputLine::Match(MatchedLine {
                        line_no: i + 1,
                        content: lines[i].clone(),
                        match_ranges,
                    }));
                } else {
                    output_lines.push(OutputLine::Context {
                        line_no: i + 1,
                        content: lines[i].clone(),
                    });
                }
            }
        }

        FileResult {
            filename,
            output_lines,
            match_count,
            has_match,
        }
    }
}

// ─────────────────────────── stdin helper ─────────────────────────────────

fn read_stdin() -> Result<Vec<String>, GrepError> {
    let stdin = io::stdin();
    let lines = stdin
        .lock()
        .lines()
        .collect::<Result<Vec<String>, io::Error>>()?;
    Ok(lines)
}

// ─────────────────────────────── tests ────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::matcher::Matcher;
    use clap::Parser;

    fn cfg(args: &[&str]) -> Config {
        let mut full = vec!["rgrep"];
        full.extend_from_slice(args);
        Config::parse_from(full)
    }

    fn make_searcher<'a>(config: &'a Config, matcher: &'a Matcher) -> Searcher<'a> {
        Searcher::new(config, matcher)
    }

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    // ── basic matching ─────────────────────────────────────────────────────

    #[test]
    fn finds_matching_lines() {
        let c = cfg(&["hello"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        let r = s.search_lines(lines(&["hello world", "goodbye", "hello again"]), None);
        assert_eq!(r.match_count, 2);
        assert!(r.has_match);
    }

    #[test]
    fn no_match_gives_empty_result() {
        let c = cfg(&["zzz"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        let r = s.search_lines(lines(&["hello", "world"]), None);
        assert_eq!(r.match_count, 0);
        assert!(!r.has_match);
        assert!(r.output_lines.is_empty());
    }

    // ── max count ──────────────────────────────────────────────────────────

    #[test]
    fn respects_max_count() {
        let c = cfg(&["-m", "1", "hello"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        let r = s.search_lines(lines(&["hello one", "hello two", "hello three"]), None);
        assert_eq!(r.match_count, 1);
    }

    // ── context lines ──────────────────────────────────────────────────────

    #[test]
    fn after_context_included() {
        let c = cfg(&["-A", "1", "match"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        let r = s.search_lines(lines(&["before", "match", "after", "more"]), None);
        // Should have: Match("match") + Context("after")
        assert_eq!(r.output_lines.len(), 2);
        assert!(matches!(&r.output_lines[0], OutputLine::Match(_)));
        assert!(matches!(&r.output_lines[1], OutputLine::Context { .. }));
    }

    #[test]
    fn before_context_included() {
        let c = cfg(&["-B", "1", "match"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        let r = s.search_lines(lines(&["before", "match", "after"]), None);
        // Should have: Context("before") + Match("match")
        assert_eq!(r.output_lines.len(), 2);
        assert!(matches!(&r.output_lines[0], OutputLine::Context { .. }));
        assert!(matches!(&r.output_lines[1], OutputLine::Match(_)));
    }

    #[test]
    fn context_flag_sets_both_sides() {
        let c = cfg(&["-C", "1", "match"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        let r = s.search_lines(lines(&["before", "match", "after"]), None);
        // Context("before") + Match("match") + Context("after") = 3
        assert_eq!(r.output_lines.len(), 3);
    }

    #[test]
    fn separator_inserted_between_non_contiguous_blocks() {
        let c = cfg(&["-C", "1", "match"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        // lines 0=match, 1=gap, 2=gap, 3=gap, 4=match
        let r = s.search_lines(lines(&["match", "gap1", "gap2", "gap3", "match"]), None);
        // block1: Context? + Match(0) + Context(1)
        // separator
        // block2: Context(3) + Match(4)
        let has_sep = r
            .output_lines
            .iter()
            .any(|l| matches!(l, OutputLine::Separator));
        assert!(has_sep);
    }

    #[test]
    fn overlapping_context_blocks_are_merged() {
        let c = cfg(&["-C", "2", "match"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        // Two matches only 1 line apart; their -C 2 windows overlap → merged
        let r = s.search_lines(lines(&["a", "match", "b", "match", "c"]), None);
        let has_sep = r
            .output_lines
            .iter()
            .any(|l| matches!(l, OutputLine::Separator));
        assert!(!has_sep, "overlapping blocks must not be separated");
    }

    // ── filename stored ────────────────────────────────────────────────────

    #[test]
    fn filename_stored_in_result() {
        let c = cfg(&["hello"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        let r = s.search_lines(lines(&["hello"]), Some("my_file.txt".to_string()));
        assert_eq!(r.filename.as_deref(), Some("my_file.txt"));
    }

    #[test]
    fn stdin_result_has_no_filename() {
        let c = cfg(&["hello"]);
        let m = Matcher::new(&c).unwrap();
        let s = make_searcher(&c, &m);
        let r = s.search_lines(lines(&["hello"]), None);
        assert!(r.filename.is_none());
    }
}
