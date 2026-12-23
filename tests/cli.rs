//! The binary as a caller sees it: its command line, exit status and what it logs.

use sliplib_config::v2::Platform;
use sliplib_tool::test_support::{TwoNodes, written};
use std::process::Command;

#[test]
fn apply_as_a_user_takes_every_node_of_openwrt_and_stops_at_the_first_router() {
    let file = written(&TwoNodes::default().text(Platform::OpenWRT));
    let output = Command::new(env!("CARGO_BIN_EXE_slipmesh-openwrt"))
        .args(["apply", "--user", "ops", "--in"])
        .arg(file.path())
        .env_remove("RUST_LOG")
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(!output.status.success(), "{:?}", output.status);
    let log = String::from_utf8(output.stderr).unwrap();
    assert!(log.contains("slipmesh-openwrt failed"), "{log}");
    assert!(
        log.contains("node-b") && log.contains("failed to run ssh"),
        "{log}"
    );
}
