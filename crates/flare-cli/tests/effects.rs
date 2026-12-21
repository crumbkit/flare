//! The effects that each command's help declares: every command that calls
//! a flare server, its stores or a browser says it is open-world, and the
//! commands that read only flare's own files and records say they are
//! closed-world.
#![cfg(test)]

use clap::CommandFactory as _;
use flare_cli::{Cli, TOOL};

/// The first words of the commands that reach nothing outside flare: they
/// read a log file, flare's own command tree and documents, flare's usage
/// log, the skill that flare embeds, or print the completion script.
const CLOSED_WORLD: &[&str] = &[
    "metrics",
    "commands",
    "schemas",
    "self",
    "skills",
    "completion",
];

/// The path of every leaf of `command`'s tree, below its root.
fn leaves(command: &clap::Command, above: &[String], paths: &mut Vec<Vec<String>>) {
    let children: Vec<&clap::Command> = command
        .get_subcommands()
        .filter(|child| child.get_name() != "help")
        .collect();
    if children.is_empty() {
        paths.push(above.to_vec());
        return;
    }
    for child in children {
        let mut path = above.to_vec();
        path.push(child.get_name().to_owned());
        leaves(child, &path, paths);
    }
}

/// The effects line that `path`'s help leaf declares.
fn effects_line(path: &[String]) -> &'static str {
    let leaf = TOOL
        .get_help()
        .get_leaves()
        .iter()
        .find(|leaf| {
            leaf.path()
                .iter()
                .copied()
                .eq(path.iter().map(String::as_str))
        })
        .unwrap_or_else(|| panic!("flare {} has no help leaf", path.join(" ")));
    leaf.get_effects()
        .unwrap_or_else(|| panic!("flare {} declares no effects", path.join(" ")))
        .line()
}

/// Every leaf of flare's command tree, split by whether it reaches outside
/// flare.
fn split() -> (Vec<Vec<String>>, Vec<Vec<String>>) {
    let mut paths = Vec::new();
    leaves(&Cli::command(), &[], &mut paths);
    paths
        .into_iter()
        .partition(|path| !CLOSED_WORLD.contains(&path[0].as_str()))
}

#[test]
fn every_leaf_that_calls_a_server_declares_open_world() {
    let (open, _) = split();
    assert!(open.len() > 20, "{open:?}");
    for path in open {
        let line = effects_line(&path);
        assert!(
            line.contains("open-world"),
            "flare {}: {line}",
            path.join(" ")
        );
    }
}

#[test]
fn the_commands_that_read_only_flares_own_files_stay_closed_world() {
    let (_, closed) = split();
    for first in ["metrics", "schemas", "skills", "self", "commands"] {
        assert!(
            closed.iter().any(|path| path[0] == first),
            "no closed-world leaf under {first}: {closed:?}"
        );
    }
    for path in closed {
        let line = effects_line(&path);
        assert!(
            line.contains("closed-world"),
            "flare {}: {line}",
            path.join(" ")
        );
    }
}
