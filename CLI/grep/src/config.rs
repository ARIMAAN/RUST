use clap::Parser;

// ─────────────────────────── CLI Config ───────────────────────────────────

/// A feature-rich grep clone written in Rust.
#[derive(Parser, Debug)]
#[command(
    name        = "rgrep",
    version     = "1.0.0",
    about       = "Search for PATTERN in each FILE (or standard input).",
    long_about  = None,
    after_help  =
"EXAMPLES:
  rgrep pattern file.txt
  rgrep -rni pattern ./src
  rgrep -e pat1 -e pat2 file.txt
  rgrep -A 2 -B 2 pattern file.txt
  rgrep --color=always -w word file.txt
  echo 'hello world' | rgrep hello
  rgrep -r --include='*.rs' TODO ./src

EXIT STATUS:
  0   One or more matches found
  1   No matches found
  2   An error occurred",
    disable_help_flag = true
)]
pub struct Config {
    // ── Positional ──────────────────────────────────────────────────────────
    /// Pattern to search for (not required when -e is used)
    #[arg(
        value_name = "PATTERN",
        required_unless_present = "regexp",
        help = "Pattern to search for"
    )]
    pub pattern: Option<String>,

    /// Files or directories to search (reads stdin when omitted)
    #[arg(value_name = "PATH", help = "Files or directories to search")]
    pub paths: Vec<String>,

    // ── Pattern selection ───────────────────────────────────────────────────
    /// Use PATTERN as the pattern; can be given multiple times
    #[arg(
        short = 'e',
        long = "regexp",
        value_name = "PATTERN",
        help = "Use PATTERN (may be given multiple times)"
    )]
    pub regexp: Vec<String>,

    /// Treat PATTERN as a fixed string, not a regular expression
    #[arg(
        short = 'F',
        long = "fixed-strings",
        help = "Interpret PATTERN as a fixed string"
    )]
    pub fixed_strings: bool,

    /// Ignore case distinctions in PATTERN and input data
    #[arg(short = 'i', long = "ignore-case", help = "Ignore case when matching")]
    pub ignore_case: bool,

    /// Match only whole words (surround PATTERN with \\b word-boundaries)
    #[arg(short = 'w', long = "word-regexp", help = "Match only whole words")]
    pub word_regexp: bool,

    /// Require the entire line to match PATTERN
    #[arg(
        short = 'x',
        long = "line-regexp",
        help = "Select only lines with an exact full-line match"
    )]
    pub line_regexp: bool,

    /// Invert the sense of matching (select non-matching lines)
    #[arg(
        short = 'v',
        long = "invert-match",
        help = "Print lines that do NOT match PATTERN"
    )]
    pub invert_match: bool,

    // ── Output control ──────────────────────────────────────────────────────
    /// Suppress normal output; exit 0 if any match is found
    #[arg(
        short = 'q',
        long = "quiet",
        help = "Suppress all output; exit 0 on first match"
    )]
    pub quiet: bool,

    /// Print only the matched (non-empty) parts of each matching line
    #[arg(
        short = 'o',
        long = "only-matching",
        help = "Print only the matched portion of the line"
    )]
    pub only_matching: bool,

    /// Print a count of matching lines per file instead of the lines themselves
    #[arg(
        short = 'c',
        long = "count",
        help = "Print a count of matching lines per file"
    )]
    pub count: bool,

    /// Print only names of files that contain a match
    #[arg(
        short = 'l',
        long = "files-with-matches",
        help = "Print only names of files with at least one match"
    )]
    pub files_with_matches: bool,

    /// Print only names of files that contain NO matches
    #[arg(
        short = 'L',
        long = "files-without-match",
        help = "Print only names of files with no matches"
    )]
    pub files_without_match: bool,

    /// Stop reading a file after NUM matching lines
    #[arg(
        short = 'm',
        long = "max-count",
        value_name = "NUM",
        help = "Stop after NUM matching lines"
    )]
    pub max_count: Option<usize>,

    // ── Line prefix control ─────────────────────────────────────────────────
    /// Prefix each output line with the 1-based line number
    #[arg(
        short = 'n',
        long = "line-number",
        help = "Prefix each output line with its line number"
    )]
    pub line_number: bool,

    /// Print filename for each match (default when multiple files are searched)
    #[arg(
        short = 'H',
        long = "with-filename",
        help = "Always print the filename prefix"
    )]
    pub with_filename: bool,

    /// Suppress the filename prefix on output lines
    #[arg(
        short = 'h',
        long = "no-filename",
        help = "Never print the filename prefix"
    )]
    pub no_filename: bool,

    // ── Context lines ───────────────────────────────────────────────────────
    /// Print NUM lines of trailing context after each match
    #[arg(
        short = 'A',
        long = "after-context",
        value_name = "NUM",
        help = "Print NUM lines of trailing context"
    )]
    pub after_context: Option<usize>,

    /// Print NUM lines of leading context before each match
    #[arg(
        short = 'B',
        long = "before-context",
        value_name = "NUM",
        help = "Print NUM lines of leading context"
    )]
    pub before_context: Option<usize>,

    /// Print NUM lines of context before and after each match
    #[arg(
        short = 'C',
        long = "context",
        value_name = "NUM",
        help = "Print NUM lines of context around each match"
    )]
    pub context: Option<usize>,

    // ── File/directory selection ────────────────────────────────────────────
    /// Recursively search all files under each directory
    #[arg(
        short = 'r',
        long = "recursive",
        help = "Recursively search directories"
    )]
    pub recursive: bool,

    /// Search only files whose names match GLOB
    #[arg(
        long = "include",
        value_name = "GLOB",
        help = "Search only files matching GLOB (e.g. '*.rs')"
    )]
    pub include: Option<String>,

    /// Skip files whose names match GLOB
    #[arg(
        long = "exclude",
        value_name = "GLOB",
        help = "Skip files matching GLOB (e.g. '*.txt')"
    )]
    pub exclude: Option<String>,

    // ── Colour ──────────────────────────────────────────────────────────────
    /// Control colour output: always | never | auto
    #[arg(
        long = "color",
        value_name = "WHEN",
        default_value = "auto",
        help = "Use colour output: always, never, or auto"
    )]
    pub color: String,

    // ── Help ────────────────────────────────────────────────────────────────
    /// Print help information and exit
    /// (-h is reserved for --no-filename, matching real grep behaviour)
    #[arg(long = "help", action = clap::ArgAction::Help, global = true)]
    pub help: Option<bool>,
}
