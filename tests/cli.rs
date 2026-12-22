//! The binary as a caller sees it: its command line, exit status and what it logs.

use sliplib_config::v2::Platform;
use sliplib_tool::test_support::{TwoNodes, written};
use std::process::Command;

#[test]
fn a_node_of_another_platform_is_refused_before_any_router_is_reached() {
    let file = written(&TwoNodes::default().text(Platform::OpenWRT));
    let output = Command::new(env!("CARGO_BIN_EXE_slipmesh-openwrt"))
        .args(["apply", "--node", "node-a", "--in"])
        .arg(file.path())
        .env_remove("RUST_LOG")
        .output()
        .unwrap();

    assert!(!output.status.success(), "{:?}", output.status);
    let log = String::from_utf8(output.stderr).unwrap();
    assert!(log.contains("slipmesh-openwrt failed"), "{log}");
    assert!(
        log.contains(r#"node \"node-a\" is a `talos` node"#),
        "{log}"
    );
}
