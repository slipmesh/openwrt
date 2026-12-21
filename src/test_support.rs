//! The configs of `node-b`, of `openwrt`, in sliplib's network of two nodes.

use sliplib_config::awg::AwgConfig;
use sliplib_config::router::RouterConfig;
use sliplib_config::v2::Platform;
use sliplib_tool::Targets;
use sliplib_tool::test_support::{TwoNodes, written};

/// The configs of `node-b` in `text`.
pub fn configs(text: &str) -> (AwgConfig, RouterConfig) {
    let file = written(text);
    let targets = Targets {
        inputs: vec![file.path()],
        nodes: vec!["node-b".to_owned()],
        check: false,
        diff: false,
        user: None,
    };
    let (_, configs) = targets.read_nodes(Platform::OpenWRT).unwrap().remove(0);
    (configs.awg, configs.router)
}

/// The network of `link`, as `TwoNodes` has it.
pub fn text(link: &str) -> String {
    TwoNodes {
        link,
        ..TwoNodes::default()
    }
    .text(Platform::OpenWRT)
}

/// The configs of `node-b` on the link `link`.
pub fn network(link: &str) -> (AwgConfig, RouterConfig) {
    configs(&text(link))
}
