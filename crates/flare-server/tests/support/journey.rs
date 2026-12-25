//! The command that runs one Playwright journey of ui/flare against a
//! server that a test started.
//!
//! Playwright empties its output folder when a run starts. Journey tests run
//! at once, so each journey writes to a folder of its own,
//! `test-results/<journey>`, and no journey empties another's.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus};

/// One journey's Playwright run, which a test gives its environment and
/// then runs.
pub struct Journey(Command);

/// Prints the journey's arguments and leaves out its environment, which
/// holds session cookies.
impl std::fmt::Debug for Journey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let args: Vec<_> = self.0.get_args().collect();
        f.debug_tuple("Journey").field(&args).finish()
    }
}

/// The run of the journey in `tests/acceptance/<spec>` from `ui`, the
/// ui/flare directory, with its output in `test-results/<journey>`, where
/// the journey is `spec` without `.spec.ts`.
pub fn journey(ui: impl AsRef<Path>, spec: &str) -> Journey {
    let name = spec.strip_suffix(".spec.ts").unwrap_or(spec);
    #[expect(
        clippy::disallowed_methods,
        reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
    )]
    let mut command = Command::new("pnpm");
    command
        .args(["exec", "playwright", "test"])
        .arg(format!("tests/acceptance/{spec}"))
        .arg("--output")
        .arg(format!("test-results/{name}"))
        .current_dir(ui);
    Journey(command)
}

impl Journey {
    /// Sets the journey's environment variable `key` to `value`.
    #[must_use]
    pub fn env(mut self, key: &str, value: impl AsRef<OsStr>) -> Self {
        self.0.env(key, value);
        self
    }

    /// The command this journey runs.
    #[must_use]
    pub fn command(&self) -> &Command {
        &self.0
    }

    /// Runs the journey and waits for Playwright to exit.
    ///
    /// # Errors
    ///
    /// Returns the error of starting pnpm.
    pub fn status(mut self) -> io::Result<ExitStatus> {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        self.0.status()
    }
}
