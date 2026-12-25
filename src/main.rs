mod map;
mod outline;
mod read;
mod seams;
mod walk;

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Strange Systems Sightline — zero-index codebase navigation")]
enum Cli {
    /// Macro topology, gravity wells, spine files, invariants, and churn
    Map {
        #[arg(default_value = ".")]
        root: PathBuf,
        #[arg(long, default_value_t = 7)]
        days: u32,
        #[arg(long, default_value_t = 12)]
        top: usize,
    },
    /// Pair cross-runtime seams (Tauri IPC/events, C FFI, WGSL kernels, postMessage)
    Seams {
        #[arg(default_value = ".")]
        root: PathBuf,
    },
    /// Batched live AST outlines
    Outline {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        #[arg(long)]
        all: bool,
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Batched, disambiguated live reads
    Read {
        #[arg(required = true)]
        targets: Vec<String>,
        #[arg(long)]
        force: bool,
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Show live imports and reverse importers for a file
    Deps {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
}

fn main() -> ExitCode {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let s = info.to_string();
        if s.contains("Broken pipe") || s.contains("pipe is being closed") {
            std::process::exit(0);
        }
        prev(info);
    }));
    let res = match Cli::parse() {
        Cli::Map { root, days, top } => map::run(&root, days, top),
        Cli::Seams { root } => seams::run(&root),
        Cli::Outline { files, all, root } => outline::run(&root, &files, all),
        Cli::Read {
            targets,
            force,
            root,
        } => read::run(&root, &targets, force),
        Cli::Deps { file, root } => map::deps(&root, &file),
    };
    if let Err(e) = res {
        eprintln!("sightline: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
