//! The node's desired state from the files of `slipmesh.yaml`: its `awg` and `router` configs,
//! computed and checked by `sliplib-mesh`. The files are read as plain text; decrypting them is the
//! caller's.

use sliplib_config::v2::{File, Platform};
use sliplib_mesh::Mesh;
use sliplib_mesh::render::{NodeConfigs, node_configs};
use std::path::PathBuf;

/// The configs of `node`, a node of `openwrt`: this tool configures no other.
pub fn read_node(inputs: &[PathBuf], node: &str) -> anyhow::Result<NodeConfigs> {
    let files = File::open(inputs)?;
    let network = Mesh::of(&files)?;
    network.node_on(node, Platform::OpenWRT)?;
    Ok(node_configs(&network, node)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{fixture, written};

    #[test]
    fn a_node_of_another_platform_is_refused_naming_it() {
        let file = written(&fixture("wireguard: {port: 51820}"));
        let error = read_node(&[file.path()], "node-a").unwrap_err().to_string();
        assert!(error.contains("\"node-a\" is a `talos` node"), "{error}");
    }
}
