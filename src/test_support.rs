//! The configs of `node-b`, of `openwrt`, in sliplib's network of two nodes.

use sliplib_config::awg::AwgConfig;
use sliplib_config::router::RouterConfig;
use sliplib_config::v2::{File, Platform};
use sliplib_mesh::Mesh;
use sliplib_mesh::render::node_configs;
use sliplib_tool::test_support::{TwoNodes, written};

/// The configs of `node-b` in `text`.
pub fn configs(text: &str) -> (AwgConfig, RouterConfig) {
    let files = File::open(&[written(text).path()]).unwrap();
    let configs = node_configs(&Mesh::of(&files).unwrap(), "node-b").unwrap();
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
