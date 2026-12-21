//! How `flare share --dry-run --out` ends once it wrote its file.
//!
//! crumbkit ends every dry run that prints text with the line
//! [`NOTHING_CHANGED`], which is false for this one, and crumbkit 0.6.12 has
//! no setting for the line. [`finish_written`] therefore prints through a
//! writer that puts [`WROTE`] in its place.
//!
//! Shortcut: crumbkit fits a table to a terminal and styles its cells only
//! over the standard sink. This command's sink is built with `Sink::new`
//! and no styles, so its table prints at its full width and loses the
//! colours of its cells at a terminal; flare's share rows set no cell style
//! today, so nothing is lost yet. A crumbkit that lets a dry run say what
//! it wrote replaces this module.

use crate::codes::Failed;
use crate::documents::{SHARE, ShareOut};
use crumbkit::{Run, Sink};
use std::io::{self, Write};
use std::process::ExitCode;

/// The line with which crumbkit ends a dry run.
const NOTHING_CHANGED: &[u8] = b"This was a dry run, so nothing changed.\n";

/// The line that takes its place. The result above it names the file.
const WROTE: &[u8] =
    b"This was a dry run, so nothing was shared. The command wrote only the file named by --out.\n";

/// Prints `result` as [`crumbkit::finish`] does, and ends the text of a dry
/// run that wrote its file with [`WROTE`].
pub(crate) fn finish_written(run: Run, result: Result<ShareOut, Failed>) -> ExitCode {
    #[expect(
        clippy::disallowed_methods,
        reason = "crumbkit writes the output, and only a sink over these streams lets its last line be replaced (CLI-1)"
    )]
    let sink = &mut Sink::new(io::stdout(), Corrected(io::stderr()));
    ExitCode::from(crumbkit::finish_to(sink, run, SHARE, result))
}

/// Passes each write on, and writes [`WROTE`] for [`NOTHING_CHANGED`],
/// which crumbkit writes in one piece. A crumbkit that words or splits the
/// line otherwise fails the test of this output in `tests/dry_run_out.rs`.
struct Corrected<W>(W);

impl<W: Write> Write for Corrected<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes == NOTHING_CHANGED {
            self.0.write_all(WROTE)?;
            return Ok(bytes.len());
        }
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
