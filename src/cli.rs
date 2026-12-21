//! CLI surface: `slipmesh-openwrt --node=node-b [--check] [--diff] --in <files>...`, modeled on
//! `ansible-playbook --check --diff`.

use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = env!("CARGO_BIN_NAME"),
    bin_name = env!("CARGO_BIN_NAME"),
    version,
    about = "Converges an OpenWrt router over SSH to its node's desired state in slipmesh.yaml"
)]
pub struct Cli {
    /// The router's node in the files.
    #[arg(long)]
    pub node: String,

    /// Compute the diff against the router's current state but never apply it.
    #[arg(long)]
    pub check: bool,

    /// Print the computed add/update/remove plan to stdout - independent of --check.
    #[arg(long)]
    pub diff: bool,

    /// The files of slipmesh.yaml as plain text, laid over each other; may be repeated. A wrapper
    /// that decrypts them passes their paths here.
    #[arg(long = "in", num_args = 1.., required = true)]
    pub inputs: Vec<PathBuf>,
}
