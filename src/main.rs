mod bird;
mod firewall;
mod plan;
mod run;
#[cfg(test)]
mod test_support;
mod uci;

use sliplib_config::v2::Platform;
use sliplib_tool::Spec;

const SPEC: Spec = Spec {
    platform: Platform::OpenWRT,
    command: "apply",
    about: "Converge the routers to their state in slipmesh.yaml",
    ssh: true,
};

fn main() -> std::process::ExitCode {
    sliplib_tool::main(clap::command!(), &SPEC, &run::OpenWrt)
}
