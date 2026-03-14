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
    // Parse CLI args first so we can inspect flags (e.g. --quiet) before moving
    // the config into `run`.
    let config = Config::parse();
    let quiet = config.quiet;

    std::process::exit(match run(config) {
        Ok(true) => 0, // match found
        Ok(false) => {
            // Print a user-visible message when no matches were found,
            // unless the user requested quiet mode.
            if !quiet {
                println!("rgrep: no matches found");
            }
            0 // no match
        }
        Err(e) => {
            eprintln!("rgrep: {}", e);
            2 // error
        }
    });
}
