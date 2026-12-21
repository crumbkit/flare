//! `flare` at a pseudo-terminal: what it prints there is what it prints in
//! a pipe, apart from colour (CLI-11), and with `NO_COLOR` set it prints no
//! colour at all (CLI-14).
//!
//! Each run's standard output is the terminal side of a new pseudo-terminal
//! 400 columns wide, so no table is fitted to the width. Standard error
//! stays a pipe, or shares the terminal when a test asks. The terminal
//! turns each line feed into a carriage return and a line feed, which the
//! comparison undoes.
//!
//! flare prints no colour today: its rows give no cell a style, and it
//! builds crumbkit without the `color` feature that styles help and the
//! `error:` label. The tests hold that, and hold the rule for a later
//! change that adds colour.
#![cfg(test)]

#[path = "support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is shared test support, and these tests use part of it"
)]
pub mod loopback_scratch;
#[path = "support/run.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the run helper is test support, and each test file uses part of it"
)]
pub mod run;

use flare_cli::TOOL;
use nix::pty::{Winsize, openpty};
use run::Home;
use std::io::Read as _;
use std::process::Stdio;

/// What one run printed on each stream, and its exit code.
#[derive(Debug, PartialEq, Eq)]
struct Printed {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// A fresh home whose working directory holds the example fixtures:
/// `review.md`, `flare.log` and `flare.log.1`.
fn fresh() -> Home {
    let home = Home::new();
    for name in ["review.md", "flare.log", "flare.log.1"] {
        let fixture = std::path::Path::new("tests/fixtures/examples").join(name);
        #[expect(
            clippy::disallowed_methods,
            reason = "a test copies its fixture files directly"
        )]
        std::fs::copy(fixture, home.path().join(name)).unwrap();
    }
    home
}

/// `text` with the scratch directory's path replaced, so two homes print
/// the same words.
fn neutral(home: &Home, text: &str) -> String {
    text.replace(home.path().to_str().unwrap(), "<home>")
}

/// Runs `args` in a fresh home with both streams on pipes.
fn in_a_pipe(args: &[&str]) -> Printed {
    let home = fresh();
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let output = home
        .command(args)
        .current_dir(home.path())
        .output()
        .unwrap();
    Printed {
        code: output.status.code(),
        stdout: neutral(&home, &String::from_utf8_lossy(&output.stdout)),
        stderr: neutral(&home, &String::from_utf8_lossy(&output.stderr)),
    }
}

/// Which streams a run at a terminal puts on the pseudo-terminal.
#[derive(Clone, Copy, Debug)]
enum Streams {
    /// Standard output alone; standard error stays a pipe.
    Output,
    /// Both standard output and standard error.
    Both,
}

/// Runs `args` in a fresh home with `streams` at a pseudo-terminal, and
/// with `NO_COLOR=1` when `no_color` is set.
fn at_a_terminal(args: &[&str], streams: Streams, no_color: bool) -> Printed {
    let home = fresh();
    let size = Winsize {
        ws_row: 50,
        ws_col: 400,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let pty = openpty(&size, None).unwrap();
    let mut command = home.command(args);
    let errors = match streams {
        Streams::Output => Stdio::piped(),
        Streams::Both => Stdio::from(pty.slave.try_clone().unwrap()),
    };
    command
        .current_dir(home.path())
        .env("TERM", "xterm-256color")
        .stdout(Stdio::from(pty.slave))
        .stderr(errors);
    if no_color {
        command.env("NO_COLOR", "1");
    }
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let mut child = command.spawn().unwrap();
    // The command holds the slave's only other copy, which the `Command`
    // dropped with itself, so the master reads to its end once the run
    // ends. A pseudo-terminal holds little, so a thread reads it while the
    // command runs.
    drop(command);
    let mut master = std::fs::File::from(pty.master);
    #[expect(
        clippy::disallowed_methods,
        reason = "the test joins its one reader thread before it returns"
    )]
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut buffer = [0_u8; 4096];
        loop {
            match master.read(&mut buffer) {
                // Linux ends a closed pseudo-terminal with EIO.
                Ok(0) | Err(_) => break,
                Ok(read) => bytes.extend_from_slice(buffer.get(..read).unwrap()),
            }
        }
        bytes
    });
    let mut stderr = String::new();
    if let Some(mut errors) = child.stderr.take() {
        errors.read_to_string(&mut stderr).unwrap();
    }
    let status = child.wait().unwrap();
    let stdout = reader.join().unwrap();
    Printed {
        code: status.code(),
        stdout: neutral(
            &home,
            &String::from_utf8_lossy(&stdout).replace("\r\n", "\n"),
        ),
        stderr: neutral(&home, &stderr),
    }
}

/// `text` without its escape sequences: a control sequence, `ESC [` up to
/// its final byte, and an operating-system command, `ESC ]` up to BEL or
/// `ESC \`.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for next in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(next) = chars.next() {
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\u{1b}' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The command line of every example that needs nothing a test lacks,
/// such as a server, a browser or the date.
fn runnable_examples() -> Vec<Vec<&'static str>> {
    TOOL.get_help()
        .get_leaves()
        .iter()
        .flat_map(|leaf| {
            leaf.get_examples()
                .iter()
                .filter(|example| example.get_needs().is_empty())
                .map(|example| [leaf.path(), example.words()].concat())
        })
        .collect()
}

#[test]
fn output_at_a_terminal_matches_a_pipe() {
    let examples = runnable_examples();
    assert!(
        examples
            .iter()
            .any(|words| words.first() == Some(&"metrics")),
        "{examples:?}"
    );
    for words in examples {
        let piped = in_a_pipe(&words);
        let shown = at_a_terminal(&words, Streams::Output, false);
        assert_eq!(
            Printed {
                stdout: plain(&shown.stdout),
                ..shown
            },
            piped,
            "flare {}",
            words.join(" ")
        );
    }
}

#[test]
fn no_color_prints_no_colour_codes_at_a_terminal() {
    let mut runs = runnable_examples();
    // A failure, whose `error:` label is where a terminal would show colour.
    runs.push(vec!["metrics", "missing.log"]);
    for words in runs {
        let shown = at_a_terminal(&words, Streams::Both, true);
        assert!(
            !shown.stdout.contains('\u{1b}'),
            "flare {}: {shown:?}",
            words.join(" ")
        );
    }
    let failed = at_a_terminal(&["metrics", "missing.log"], Streams::Both, true);
    assert_eq!(failed.code, Some(1), "{failed:?}");
    assert!(failed.stdout.contains("error:"), "{failed:?}");
}
