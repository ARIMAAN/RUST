// ─────────────────────────── rgrep – binary entry point ───────────────────
//
// Exit codes (POSIX grep compatible)
//   0  – one or more lines matched
//   1  – no lines matched
//   2  – an error occurred (bad regex, unreadable file, …)
// ──────────────────────────────────────────────────────────────────────────

use clap::Parser;
use grep::config::Config;
use grep::run;

fn main() {
    let config = Config::parse();

    std::process::exit(match run(config) {
        Ok(true) => 0,  // match found
        Ok(false) => 1, // no match
        Err(e) => {
            eprintln!("rgrep: {}", e);
            2 // error
        }
    });
}
