//! Fixtures shared by every module's tests. Key material is generated here and nowhere else: a
//! key pasted into a test from a live config is published with the repository.

use sliplib_config::awg::AwgConfig;
use sliplib_config::router::RouterConfig;
use sliplib_secrets::wireguard::encode_key;
use std::path::PathBuf;

/// A WireGuard-shaped key made of `label` repeated to 32 bytes: distinct per label, the same on
/// every run, and plain text once decoded, so it can't be mistaken for a real one.
pub fn wg_key(label: &str) -> String {
    let mut bytes = [0u8; 32];
    for (b, l) in bytes.iter_mut().zip(label.bytes().cycle()) {
        *b = l;
    }
    encode_key(&bytes)
}

/// A network of `node-a`, of `talos`, with an endpoint, and `node-b`, of `openwrt`, without, on
/// the link `a-b` whose type and settings `link` holds; `nodes` and `links` add to theirs.
pub fn fixture_with(link: &str, nodes: &str, links: &str) -> String {
    format!(
        r#"slipmesh: {{kind: network, version: 2, revision: 1}}
addressing:
  loopback: {{ipv4: 198.51.100.0/25, ipv6: "3fff::/64"}}
routing:
  bgp: {{as: 64496}}
mesh:
  interface_prefix: mesh-
  links:
    a-b: {{type: {kind}, ends: {{node-a: {{}}, node-b: {{}}}}, {link}}}
{links}
nodes:
  node-a:
    platform: talos
    node_id: 0.0.0.1
    underlay: {{wan: {{endpoint: {{ipv4: 192.0.2.1}}}}}}
    wireguard: {{private_key: "{a}"}}
  node-b:
    platform: openwrt
    node_id: 0.0.0.2
    underlay: {{wan: {{}}}}
    wireguard: {{private_key: "{b}"}}
{nodes}
"#,
        kind = link.split(':').next().unwrap_or_default().trim(),
        a = wg_key("node-a"),
        b = wg_key("node-b"),
    )
}

pub fn fixture(link: &str) -> String {
    fixture_with(link, "", "")
}

/// In a directory of its own, gone with the value.
pub struct Written(tempfile::TempDir);

impl Written {
    pub fn path(&self) -> PathBuf {
        self.0.path().join("slipmesh.yaml")
    }
}

pub fn written(text: &str) -> Written {
    let file = Written(tempfile::tempdir().unwrap());
    std::fs::write(file.path(), text).unwrap();
    file
}

/// The configs of `host` in `text`.
pub fn configs(text: &str, host: &str) -> (AwgConfig, RouterConfig) {
    let file = written(text);
    let configs = crate::slipmesh::read_node(&[file.path()], host).unwrap();
    (configs.awg, configs.router)
}

/// The configs of `host` in [`fixture`] of `link`.
pub fn network(host: &str, link: &str) -> (AwgConfig, RouterConfig) {
    configs(&fixture(link), host)
}
