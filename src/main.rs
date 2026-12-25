mod map;
mod outline;
mod read;
mod seams;
mod walk;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "sightline",
    about = "Strange Systems Sightline — zero-index codebase navigation"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Macro topology, gravity wells, spine files (fan-in), invariants, and recent churn
    Map {
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Days of git history for churn overlay
        #[arg(long, default_value_t = 7)]
        days: u32,
        /// Max rows per ranked section
        #[arg(long, default_value_t = 12)]
        top: usize,
    },
    /// Extract and pair cross-runtime seams (IPC, events, FFI, WGSL kernels, postMessage)
    Seams {
        #[arg(default_value = ".")]
        root: PathBuf,
    },
    /// Batched AST jump-table outlines for one or more files
    Outline {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Include private symbols even when public ones exist
        #[arg(long)]
        all: bool,
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Batched, disambiguated live source reads (file, file:symbol, file:Scope::symbol, file:L1-L2)
    Read {
        #[arg(required = true)]
        targets: Vec<String>,
        /// Allow dumping files larger than 300 lines whole
        #[arg(long)]
        force: bool,
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let res = match cli.cmd {
        Cmd::Map { root, days, top } => map::run(&root, days, top),
        Cmd::Seams { root } => seams::run(&root),
        Cmd::Outline { files, all, root } => outline::run(&root, &files, all),
        Cmd::Read {
            targets,
            force,
            root,
        } => read::run(&root, &targets, force),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sightline: {e}");
            ExitCode::FAILURE
        }
    }
}
