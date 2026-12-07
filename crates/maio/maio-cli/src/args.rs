// Responsibility: Declarative command-line interface definition and argument parsing via clap.

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "maio", version, about = "Asset compilation engine for .maiodb")]
pub struct Cli {
    #[arg(
        long,
        global = true,
        help = "Path to workspace root (defaults to auto-discovery)"
    )]
    pub root: Option<PathBuf>,

    #[arg(short, long, global = true, action = clap::ArgAction::Count, help = "Verbosity level")]
    pub verbose: u8,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    #[command(about = "Compile all pending tasks in the .maiodb manifest")]
    Build(BuildArgs),
    #[command(about = "Display journal summary and health status")]
    Status,
    #[command(
        name = "ls",
        alias = "list",
        about = "List all registered tasks in a tabular view"
    )]
    List(ListArgs),
    #[command(about = "Inspect a specific asset by its AssetId")]
    Inspect(InspectArgs),
    #[command(about = "Prune orphaned baked artifacts from target/assets")]
    Prune(PruneArgs),
    #[command(about = "Clear the .maiodb journal")]
    Clean,
}

#[derive(Args, Debug)]
pub struct BuildArgs {
    #[arg(
        short,
        long,
        help = "Target output directory for baked assets",
        default_value = "target/assets"
    )]
    pub out_dir: PathBuf,

    #[arg(short, long, help = "Limit worker thread count")]
    pub jobs: Option<usize>,
}

/// What `maio list` shows.
///
/// A typed set rather than a string compared against two literals: an
/// unrecognised filter used to fall through both comparisons and list
/// everything, so a typo in a script produced a superset that looked like an
/// answer. Clap refuses a value outside this enum and prints the ones it accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Filter {
    /// Every task in the journal.
    All,
    /// Tasks with no artifact yet.
    Pending,
    /// Tasks whose artifact is present.
    Completed,
}

#[derive(Args, Debug)]
pub struct ListArgs {
    #[arg(short, long, help = "Filter by status", default_value = "all")]
    pub filter: Filter,
}

#[cfg(test)]
mod tests {
    use super::{Cli, Command, Filter};
    use clap::Parser;

    fn list(filter: &str) -> Result<Command, clap::Error> {
        Cli::try_parse_from(["maio", "list", "--filter", filter]).map(|cli| cli.command)
    }

    #[test]
    fn the_three_filters_parse() {
        for (text, expected) in [
            ("all", Filter::All),
            ("pending", Filter::Pending),
            ("completed", Filter::Completed),
        ] {
            match list(text).expect(text) {
                Command::List(args) => assert_eq!(args.filter, expected),
                _ => panic!("`list` must parse as the list subcommand"),
            }
        }
    }

    #[test]
    fn an_unknown_filter_is_a_parse_error_naming_the_set() {
        let error = list("pendng").expect_err("a typo must not mean `all`");
        let rendered = error.to_string();
        assert!(
            rendered.contains("pending") && rendered.contains("completed"),
            "the refusal must name what is accepted, got: {rendered}"
        );
    }
}

#[derive(Args, Debug)]
pub struct InspectArgs {
    #[arg(help = "32-character hexadecimal AssetId")]
    pub asset_id: String,
}

#[derive(Args, Debug)]
pub struct PruneArgs {
    #[arg(
        short,
        long,
        help = "Assets directory",
        default_value = "target/assets"
    )]
    pub dir: PathBuf,
}
