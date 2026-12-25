//! The `flare` binary, which runs the command that the flare-cli library
//! holds.

use std::process::ExitCode;
use std::sync::OnceLock;

/// The usage log's writer for a run that Ctrl-C ends, which
/// `crumbkit_usage::start_under` hands over.
static INTERRUPTED: OnceLock<fn()> = OnceLock::new();

fn main() -> ExitCode {
    // A shell's completion request is answered before anything else, so it
    // writes no usage log line.
    if let Some(code) = flare_cli::complete() {
        return code;
    }
    // The usage log starts before parsing for every other run, so a refused
    // command line also leaves a line (crumbkit's KIT-8 and KIT-USE-1), and
    // FLARE_USAGE_LOG=off turns it off. The guard writes this run's line
    // when `main` returns, after the output is flushed. `start_under` takes
    // no signal. Every command but `flare serve` installs crumbkit-process's
    // forwarder after parsing: on SIGINT, SIGTERM or SIGHUP it stops the
    // child groups that flare started, such as the token command, runs this
    // writer first among its clean-ups, so the line is marked as
    // interrupted, and ends flare as the signal would. `flare serve` takes
    // SIGINT and SIGTERM through Tokio while it serves. After SIGINT
    // (Ctrl-C) it writes the line early, marked as interrupted, and after
    // SIGTERM it stops and returns, so the guard writes the line.
    let _log = crumbkit_usage::start_under(|write| {
        crumbkit_process::forward::clean_up(write);
        let _ = INTERRUPTED.set(write);
    });
    flare_cli::run(|| {
        if let Some(write) = INTERRUPTED.get() {
            write();
        }
    })
}
