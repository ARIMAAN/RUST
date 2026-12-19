# rgrep — a grep clone in Rust

A small, feature-rich command-line search tool built in Rust as a learning project. `rgrep` aims to feel like GNU `grep` / ripgrep: regex search, recursive walks, context lines, coloured matches and predictable exit codes — implemented with pure Rust crates.

<p>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021 edition-orange?logo=rust&logoColor=white">
  <img alt="CLI" src="https://img.shields.io/badge/type-CLI%20tool-blue">
</p>

---

## Features

| Area | Options |
| --- | --- |
| Pattern matching | regular expressions (`regex`), fixed strings (`-F`), ignore case (`-i`), whole word (`-w`), whole line (`-x`), invert match (`-v`), multiple patterns (`-e/--regexp`) |
| Output | line numbers (`-n`), file names (`-H` / `-h`), only matching part (`-o`), count (`-c`), files with/without matches (`-l` / `-L`), max matches per file (`-m`) |
| Context | `-A NUM`, `-B NUM`, `-C NUM` |
| Files & directories | recursive search (`-r`), include/exclude globs (`--include`, `--exclude`), multiple paths, or standard input when no path is given |
| Colour | `--color=always\|never\|auto` |
| Quiet mode | `-q` suppresses output while still using the search result for the exit status |

The CLI surface lives in `src/config.rs` (built with `clap` derive).

---

## Project structure

```text
RUST/
└── CLI/
    └── grep/
        ├── Cargo.toml         # package metadata + dependencies
        └── src/
            ├── main.rs        # binary entry point, exit handling
            ├── lib.rs         # run() orchestration and unit tests
            ├── config.rs      # CLI arguments (clap)
            ├── error.rs       # GrepError enum
            ├── matcher.rs     # regex compilation + match helpers
            ├── search.rs      # file / directory / stdin searching
            ├── output.rs      # coloured printer
            └── sample.txt     # sample input for demos
```

Dependencies: `clap`, `regex`, `colored`, `walkdir`, `glob`; tests use `tempfile`.

---

## Build and run

Requires a recent stable Rust toolchain (edition 2021).

```bash
cd CLI/grep
cargo build --release
```

Run directly with Cargo:

```bash
cargo run -- "pattern" ../../README.md
```

Or install the binary into `~/.cargo/bin`:

```bash
cargo install --path .
rgrep "fn main" src
```

---

## Usage examples

```bash
# Basic search in a file
rgrep hello sample.txt

# Recursive, case-insensitive, with line numbers
rgrep -rni "todo" ./src

# Fixed-string search (treat "." literally)
rgrep -F "3.14" sample.txt

# Whole-word match
rgrep -w cat notes.txt

# Invert match: lines that do NOT contain "error"
rgrep -v "error" log.txt

# Context lines around each match
rgrep -A 2 -B 2 "panic" log.txt

# Only show matching parts
rgrep -o "[0-9]\+" data.txt

# Count matches per file
rgrep -c "fn " src/*.rs

# Search only Rust files, skipping tests
rgrep -r --include "*.rs" --exclude "tests" "unwrap" .

# Read from standard input
echo "hello world" | rgrep hello

# Multiple patterns
rgrep -e "foo" -e "bar" file.txt

# Quiet mode (uses exit status)
rgrep -q "needle" haystack.txt
```

Show all options with:

```bash
rgrep --help
```

> Note: `-h` is reserved for `--no-filename`, matching real `grep`; use `--help` for help.

---

## Exit status

The CLI help documents the usual grep convention:

| Code | Meaning |
| --- | --- |
| `0` | One or more matches found |
| `1` | No matches found |
| `2` | Error (invalid regex, unreadable file, …) |

Current behaviour: errors exit with `2`, and when nothing matches the tool prints `rgrep: no matches found` (unless `-q`) and exits with `0`. Returning `1` for a no-match is a small known gap and a good first contribution.

---

## Tests

```bash
cd CLI/grep
cargo test
```

Unit tests in `lib.rs` cover invalid regex handling, fixed-string mode, whole-word and max-count matching, multiple `-e` patterns, quiet mode, count/list modes, and stdin/multi-file behaviour.

---

## Ideas / roadmap

- Return exit code `1` when there are no matches (align with documented behaviour).
- Parallel recursive search for large trees.
- Respect `.gitignore` when walking directories.
- Add integration tests for the binary using `assert_cmd`.
- Publish prebuilt binaries via GitHub Releases.

---

## License

No license file is included yet. Add one (e.g. MIT or Apache-2.0) before distributing the crate.
