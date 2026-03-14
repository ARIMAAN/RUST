use std::io::{self, IsTerminal, Write};

use colored::{Color, ColoredString, Colorize};

use crate::config::Config;
use crate::search::{FileResult, MatchedLine, OutputLine};

// ─────────────────────────── colour palette ───────────────────────────────

const CLR_FILENAME: Color = Color::Magenta;
const CLR_LINENO: Color = Color::Cyan;
const CLR_MATCH: Color = Color::Red;
const CLR_SEPARATOR: Color = Color::Blue;
const CLR_CONTEXT_LN: Color = Color::Green;

// ─────────────────────────── Printer ──────────────────────────────────────

/// Formats and writes search results to stdout.
///
/// One `Printer` is created per run, *after* all results are known so that
/// `show_filename` can be determined correctly (multiple files → show name).
pub struct Printer<'a> {
    config: &'a Config,
    /// Whether ANSI colour codes should be emitted.
    use_color: bool,
    /// Whether a filename prefix should be prepended to every output line.
    show_filename: bool,
}

impl<'a> Printer<'a> {
    // ── constructor ────────────────────────────────────────────────────────

    /// Create a `Printer`.
    ///
    /// `total_results` is the number of `FileResult` objects that will be
    /// printed; it is used to decide whether the filename prefix should be
    /// shown by default (real grep shows it when more than one file is
    /// searched).
    pub fn new(config: &'a Config, total_results: usize) -> Self {
        // ── colour decision ────────────────────────────────────────────────
        let use_color = match config.color.to_lowercase().as_str() {
            "always" | "yes" | "force" => true,
            "never" | "no" | "none" => false,
            // "auto" (default): emit colour only when stdout is a real terminal
            _ => io::stdout().is_terminal(),
        };

        // ── filename decision ──────────────────────────────────────────────
        // Show when: (multiple results OR recursive mode OR -H) AND NOT -h.
        let show_filename =
            !config.no_filename && (config.with_filename || config.recursive || total_results > 1);

        Self {
            config,
            use_color,
            show_filename,
        }
    }

    // ── public API ─────────────────────────────────────────────────────────

    /// Print one file's results to stdout, respecting every active flag.
    pub fn print(&self, result: &FileResult) {
        // Grab a locked handle so we don't interleave with stderr / other
        // threads and avoid repeated locking on every `println!`.
        let stdout = io::stdout();
        let mut out = stdout.lock();

        // ── -l / -L (filename-only modes) ─────────────────────────────────
        if self.config.files_with_matches {
            if result.has_match {
                self.print_filename_only(&mut out, result);
            }
            return;
        }

        if self.config.files_without_match {
            if !result.has_match {
                self.print_filename_only(&mut out, result);
            }
            return;
        }

        // ── -c (count mode) ───────────────────────────────────────────────
        if self.config.count {
            self.print_count(&mut out, result);
            return;
        }

        // ── normal / --only-matching output ───────────────────────────────
        for line in &result.output_lines {
            match line {
                OutputLine::Separator => {
                    let sep = self.paint(CLR_SEPARATOR, "--");
                    writeln!(out, "{}", sep).ok();
                }

                OutputLine::Context { line_no, content } => {
                    self.write_context_line(&mut out, result, *line_no, content);
                }

                OutputLine::Match(m) => {
                    if self.config.only_matching {
                        self.write_only_matching(&mut out, result, m);
                    } else {
                        self.write_match_line(&mut out, result, m);
                    }
                }
            }
        }
    }

    // ── filename-only helper ───────────────────────────────────────────────

    fn print_filename_only(&self, out: &mut impl Write, result: &FileResult) {
        if let Some(ref name) = result.filename {
            let s = self.paint_filename(name);
            writeln!(out, "{}", s).ok();
        } else {
            writeln!(out, "(standard input)").ok();
        }
    }

    // ── count mode ────────────────────────────────────────────────────────

    fn print_count(&self, out: &mut impl Write, result: &FileResult) {
        let count_str = if self.use_color {
            result.match_count.to_string().bold().to_string()
        } else {
            result.match_count.to_string()
        };

        if self.show_filename {
            let fname = self.filename_display(result);
            writeln!(out, "{}:{}", fname, count_str).ok();
        } else {
            writeln!(out, "{}", count_str).ok();
        }
    }

    // ── context line ──────────────────────────────────────────────────────

    fn write_context_line(
        &self,
        out: &mut impl Write,
        result: &FileResult,
        line_no: usize,
        content: &str,
    ) {
        let mut buf = String::new();

        // filename prefix (with '-' separator for context lines, like real grep)
        if self.show_filename {
            buf.push_str(&self.filename_display(result));
            buf.push('-');
        }

        // line-number prefix
        if self.config.line_number {
            let ln = if self.use_color {
                line_no.to_string().color(CLR_CONTEXT_LN).to_string()
            } else {
                line_no.to_string()
            };
            buf.push_str(&ln);
            buf.push('-');
        }

        buf.push_str(content);
        writeln!(out, "{}", buf).ok();
    }

    // ── full match line ───────────────────────────────────────────────────

    fn write_match_line(&self, out: &mut impl Write, result: &FileResult, m: &MatchedLine) {
        let mut buf = String::new();

        // filename prefix (with ':' separator for match lines)
        if self.show_filename {
            buf.push_str(&self.filename_display(result));
            buf.push(':');
        }

        // line-number prefix
        if self.config.line_number {
            buf.push_str(&self.paint_lineno(m.line_no));
            buf.push(':');
        }

        // content with highlighted match regions
        buf.push_str(&self.highlight(&m.content, &m.match_ranges));

        writeln!(out, "{}", buf).ok();
    }

    // ── only-matching mode ────────────────────────────────────────────────

    /// Print each matched fragment on its own line (grep -o behaviour).
    fn write_only_matching(&self, out: &mut impl Write, result: &FileResult, m: &MatchedLine) {
        for &(s, e) in &m.match_ranges {
            // Guard against invalid byte slices (shouldn't happen with the
            // regex crate, but be defensive).
            let Some(fragment) = m.content.get(s..e) else {
                continue;
            };
            if fragment.is_empty() {
                continue;
            }

            let mut buf = String::new();

            if self.show_filename {
                buf.push_str(&self.filename_display(result));
                buf.push(':');
            }

            if self.config.line_number {
                buf.push_str(&self.paint_lineno(m.line_no));
                buf.push(':');
            }

            buf.push_str(&self.paint_match(fragment));
            writeln!(out, "{}", buf).ok();
        }
    }

    // ── highlight helpers ─────────────────────────────────────────────────

    /// Return a copy of `line` with every byte range in `ranges` wrapped in
    /// the match colour.  Ranges outside the line bounds are silently skipped.
    fn highlight(&self, line: &str, ranges: &[(usize, usize)]) -> String {
        if !self.use_color || ranges.is_empty() {
            return line.to_string();
        }

        let mut out = String::with_capacity(line.len() + ranges.len() * 16);
        let mut cursor = 0usize;

        for &(s, e) in ranges {
            // Clamp to valid char boundaries
            if s > line.len() || e > line.len() || s > e {
                continue;
            }
            // Text before this match
            if s > cursor {
                out.push_str(&line[cursor..s]);
            }
            // The highlighted match
            out.push_str(&self.paint_match(&line[s..e]));
            cursor = e;
        }

        // Remaining text after the last match
        if cursor < line.len() {
            out.push_str(&line[cursor..]);
        }

        out
    }

    // ── colour primitives ─────────────────────────────────────────────────

    /// Generic colour painter — respects `use_color`.
    fn paint(&self, color: Color, s: &str) -> ColoredString {
        if self.use_color {
            s.color(color)
        } else {
            s.normal()
        }
    }

    fn paint_filename(&self, name: &str) -> String {
        if self.use_color {
            name.color(CLR_FILENAME).bold().to_string()
        } else {
            name.to_string()
        }
    }

    fn paint_lineno(&self, n: usize) -> String {
        if self.use_color {
            n.to_string().color(CLR_LINENO).to_string()
        } else {
            n.to_string()
        }
    }

    fn paint_match(&self, s: &str) -> String {
        if self.use_color {
            s.color(CLR_MATCH).bold().underline().to_string()
        } else {
            s.to_string()
        }
    }

    /// Returns the filename portion already formatted for prefixing
    /// (without the trailing `:` / `-`).
    fn filename_display(&self, result: &FileResult) -> String {
        match result.filename {
            Some(ref name) => self.paint_filename(name),
            None => "(standard input)".to_string(),
        }
    }
}

// ─────────────────────────────── tests ────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::search::{FileResult, MatchedLine, OutputLine};
    use clap::Parser;

    fn cfg(args: &[&str]) -> Config {
        let mut full = vec!["rgrep"];
        full.extend_from_slice(args);
        Config::parse_from(full)
    }

    fn make_result(filename: Option<&str>, lines: Vec<OutputLine>, count: usize) -> FileResult {
        FileResult {
            filename: filename.map(String::from),
            output_lines: lines,
            match_count: count,
            has_match: count > 0,
        }
    }

    fn match_line(line_no: usize, content: &str, ranges: Vec<(usize, usize)>) -> OutputLine {
        OutputLine::Match(MatchedLine {
            line_no,
            content: content.to_string(),
            match_ranges: ranges,
        })
    }

    fn ctx_line(line_no: usize, content: &str) -> OutputLine {
        OutputLine::Context {
            line_no,
            content: content.to_string(),
        }
    }

    // ── highlight ──────────────────────────────────────────────────────────

    #[test]
    fn highlight_no_color_returns_original() {
        let c = cfg(&["--color=never", "x"]);
        let p = Printer::new(&c, 1);
        let result = p.highlight("hello world", &[(0, 5)]);
        assert_eq!(result, "hello world");
    }

    #[test]
    fn highlight_empty_ranges_returns_original() {
        let c = cfg(&["--color=never", "x"]);
        let p = Printer::new(&c, 1);
        let result = p.highlight("hello world", &[]);
        assert_eq!(result, "hello world");
    }

    #[test]
    fn highlight_out_of_bounds_range_skipped() {
        let c = cfg(&["--color=never", "x"]);
        let p = Printer::new(&c, 1);
        // Range beyond string length must not panic
        let result = p.highlight("hi", &[(100, 200)]);
        // Either the original or truncated; must not panic
        let _ = result;
    }

    // ── show_filename logic ────────────────────────────────────────────────

    #[test]
    fn show_filename_true_when_multiple_results() {
        let c = cfg(&["--color=never", "x"]);
        let p = Printer::new(&c, 2);
        assert!(p.show_filename);
    }

    #[test]
    fn show_filename_false_for_single_result() {
        let c = cfg(&["--color=never", "x"]);
        let p = Printer::new(&c, 1);
        assert!(!p.show_filename);
    }

    #[test]
    fn explicit_h_flag_suppresses_filename() {
        let c = cfg(&["--color=never", "-H", "-h", "x"]);
        let p = Printer::new(&c, 10);
        assert!(!p.show_filename);
    }

    #[test]
    fn explicit_h_flag_forces_filename_for_single_result() {
        let c = cfg(&["--color=never", "-H", "x"]);
        let p = Printer::new(&c, 1);
        assert!(p.show_filename);
    }

    // ── colour selection ───────────────────────────────────────────────────

    #[test]
    fn color_never_disables_color() {
        let c = cfg(&["--color=never", "x"]);
        let p = Printer::new(&c, 1);
        assert!(!p.use_color);
    }

    #[test]
    fn color_always_enables_color() {
        let c = cfg(&["--color=always", "x"]);
        let p = Printer::new(&c, 1);
        assert!(p.use_color);
    }

    // ── files-with-matches ─────────────────────────────────────────────────

    #[test]
    fn files_with_matches_skips_no_match_result() {
        // This is primarily a smoke test: print() must not panic or write
        // anything for a result with no matches in -l mode.
        let c = cfg(&["--color=never", "-l", "x"]);
        let p = Printer::new(&c, 1);
        let r = make_result(Some("empty.txt"), vec![], 0);
        // If it doesn't panic, we're fine; output goes to stdout (not captured
        // in unit tests, but the return path is exercised).
        p.print(&r);
    }

    // ── count mode ─────────────────────────────────────────────────────────

    #[test]
    fn count_mode_smoke() {
        let c = cfg(&["--color=never", "-c", "x"]);
        let p = Printer::new(&c, 1);
        let lines = vec![match_line(1, "x here", vec![(0, 1)])];
        let r = make_result(Some("file.txt"), lines, 1);
        p.print(&r); // must not panic
    }

    // ── only-matching ──────────────────────────────────────────────────────

    #[test]
    fn only_matching_smoke() {
        let c = cfg(&["--color=never", "-o", "x"]);
        let p = Printer::new(&c, 1);
        let lines = vec![match_line(1, "x here x", vec![(0, 1), (7, 8)])];
        let r = make_result(None, lines, 1);
        p.print(&r); // must not panic
    }

    // ── separator line ─────────────────────────────────────────────────────

    #[test]
    fn separator_smoke() {
        let c = cfg(&["--color=never", "-C", "1", "x"]);
        let p = Printer::new(&c, 1);
        let out_lines = vec![
            match_line(1, "x one", vec![(0, 1)]),
            ctx_line(2, "gap"),
            OutputLine::Separator,
            ctx_line(4, "gap2"),
            match_line(5, "x two", vec![(0, 1)]),
        ];
        let r = make_result(None, out_lines, 2);
        p.print(&r); // must not panic
    }
}
