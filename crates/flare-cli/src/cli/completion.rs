//! The grammar and help of `flare completion print`, which prints the
//! script that registers flare's shell completion and writes no file. The
//! person saves the script where their shell loads it, or loads it from
//! their startup file.

use clap::Subcommand;
use crumbkit::completion::{COMPLETION_PRINT, CompletionPrint};
use crumbkit::help::{Effects, Example, Leaf};

/// The commands of `flare completion`.
#[derive(Debug, Subcommand)]
pub(crate) enum CompletionVerb {
    /// Print the script that registers flare's completion in a shell
    ///
    /// The script asks flare for the candidates at each Tab press, so it
    /// stays correct when flare's commands change. flare writes no file:
    /// load the script from the shell's startup file, or save it where the
    /// shell loads completions.
    Print(CompletionPrint),
}

/// The help of `flare completion print`.
pub(super) const PRINT_LEAF: Leaf = Leaf::new(&["completion", "print"])
    .examples(&[
        Example::new(
            &["--shell", "zsh"],
            "Print the zsh script, which source <(flare completion print --shell zsh) in ~/.zshrc loads",
        ),
        Example::new(
            &["--shell", "fish"],
            "Print the fish script, to save as ~/.config/fish/completions/flare.fish",
        ),
    ])
    .effects(Effects::read_only())
    .document(COMPLETION_PRINT);
