use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use neon_lab::baseline::{self, Epic};
use neon_lab::{contract, manifest, schema};

#[derive(Parser)]
#[command(
    name = "neon-lab",
    version,
    about = "Neon Pulse LAB-01 experiment contract tooling"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Collect this host's hardware manifest into <out>/<hostname>.json.
    Manifest {
        /// Output directory (default: results/manifests).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Comma-separated peers to measure (iperf3 -s -1 must run on each).
        #[arg(long, value_delimiter = ',')]
        peers: Vec<String>,
        /// This host's role in the lab, e.g. dev/coordinator.
        #[arg(long)]
        role: Option<String>,
    },
    /// Validate a metrics record or manifest against its schema.
    Validate { file: PathBuf },
    /// Contract operations.
    Contract {
        #[command(subcommand)]
        action: ContractAction,
    },
    /// Run one epic's reference baseline and record it under results/metrics/.
    Baseline { epic: Epic },
}

#[derive(Subcommand)]
enum ContractAction {
    /// Check the git_rev and seed in contract/experiment.toml.
    Verify,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = Path::new(".");
    let result = match cli.command {
        Command::Validate { file } => validate(root, &file),
        Command::Contract {
            action: ContractAction::Verify,
        } => contract_verify(root),
        Command::Baseline { epic } => baseline::run(root, epic).map(|pass| {
            if pass {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }),
        Command::Manifest { out, peers, role } => {
            manifest::collect(root, &manifest::Options { out, peers, role }).map(|path| {
                println!("manifest -> {}", path.display());
                ExitCode::SUCCESS
            })
        }
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn validate(root: &Path, file: &Path) -> anyhow::Result<ExitCode> {
    let errors = schema::validate_file(root, file)?;
    if errors.is_empty() {
        println!("{}: valid", file.display());
        return Ok(ExitCode::SUCCESS);
    }
    for e in &errors {
        eprintln!("{}: {e}", file.display());
    }
    Ok(ExitCode::FAILURE)
}

fn contract_verify(root: &Path) -> anyhow::Result<ExitCode> {
    let c = contract::load(root)?;
    let mismatches = contract::verify(&c);
    if mismatches.is_empty() {
        println!("contract OK: frozen at {}, seed {}", c.git_rev, c.seed);
        return Ok(ExitCode::SUCCESS);
    }
    for m in &mismatches {
        eprintln!("contract mismatch: {m}");
    }
    Ok(ExitCode::FAILURE)
}
