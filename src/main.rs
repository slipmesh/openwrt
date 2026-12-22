mod bird;
mod firewall;
mod plan;
mod run;
#[cfg(test)]
mod test_support;
mod uci;

use sliplib_config::v2::Platform;

fn main() -> std::process::ExitCode {
    sliplib_tool::main(clap::command!(), Platform::OpenWRT, run::converge)
}
