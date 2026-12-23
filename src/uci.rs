//! The node's desired `network` config: one `amneziawg` interface and its peer per link, and the
//! loopbacks on `lo`. Pure: no device here.

use anyhow::{Context, bail};
use sliplib_config::awg::{AwgConfig, InterfaceEntry, PeerEntry};
use sliplib_config::router::RouterConfig;
use sliplib_yaml::Value as Yaml;

/// The interface of the loopbacks. They go on `lo`: the netifd of 25.12 creates no dummy device,
/// and on one without carrier, such as a bridge without ports, IPv6 addresses stay tentative and
/// OSPF leaves the interface out.
pub const ROUTER_LO: &str = "router_lo";
pub const LOOPBACK_DEVICE: &str = "lo";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    One(String),
    List(Vec<String>),
}

/// A section of a UCI config: `config <kind> '<name>'` and its options in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub kind: String,
    pub options: Vec<(String, Value)>,
}

impl Section {
    pub(crate) fn new(name: &str, kind: &str) -> Self {
        Self {
            name: name.to_owned(),
            kind: kind.to_owned(),
            options: Vec::new(),
        }
    }

    pub(crate) fn one(mut self, option: &str, value: impl ToString) -> Self {
        self.options
            .push((option.to_owned(), Value::One(value.to_string())));
        self
    }

    /// An option's value, or its first: `uci show` prints a one-value option as a list.
    pub fn value(&self, option: &str) -> Option<&str> {
        let (_, value) = self.options.iter().find(|(o, _)| o == option)?;
        match value {
            Value::One(v) => Some(v),
            Value::List(v) => v.first().map(String::as_str),
        }
    }

    pub(crate) fn list(mut self, option: &str, values: impl IntoIterator<Item = String>) -> Self {
        self.options
            .push((option.to_owned(), Value::List(values.into_iter().collect())));
        self
    }
}

pub const CONFIG: &str = "network";

/// The sections of `network` this tool owns: the interfaces of `proto amneziawg` named with the
/// prefix, the peers of those, and the loopbacks' interface.
pub fn owns(prefix: &str, section: &Section) -> bool {
    match section.kind.strip_prefix("amneziawg_") {
        Some(interface) => interface.starts_with(prefix),
        None => section.name == ROUTER_LO || section.name.starts_with(prefix) && is_link(section),
    }
}

/// A link's interface, whose device netifd names after the section.
pub fn is_link(section: &Section) -> bool {
    section.kind == "interface" && section.value("proto") == Some("amneziawg")
}

/// The links' prefix as a UCI name: a section name holds no `-`.
pub fn prefix(awg: &AwgConfig) -> String {
    awg.interface_prefix.as_str().replace('-', "_")
}

/// A UCI section name holds only letters, digits and `_`, and starts with no digit.
fn is_section_name(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The interface of a link: netifd names the device after its section.
fn interface_name(awg: &AwgConfig, entry: &InterfaceEntry) -> anyhow::Result<String> {
    let prefix = awg.interface_prefix.as_str();
    if !is_section_name(&prefix.replace('-', "_")) {
        bail!(
            "mesh.interface_prefix {prefix:?} starts no UCI section name, which holds only letters, digits and `_` and starts with no digit - change the prefix"
        );
    }
    let name = entry.name.replace('-', "_");
    if !is_section_name(&name) {
        bail!(
            "the link's interface {:?} would be {name:?}, and a UCI section name holds only letters, digits and `_` and starts with no digit - rename the node",
            entry.name
        );
    }
    Ok(name)
}

pub fn desired_network(awg: &AwgConfig, router: &RouterConfig) -> anyhow::Result<Vec<Section>> {
    let mut sections = vec![router_lo(router)];
    for entry in &awg.interfaces {
        let name = interface_name(awg, entry)?;
        sections.push(interface(&name, entry)?);
        for peer in &entry.peers {
            sections.push(peer_section(&name, peer));
        }
    }
    let mut names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    names.sort_unstable();
    if let Some(pair) = names.windows(2).find(|pair| pair[0] == pair[1]) {
        bail!(
            "two sections of `network` would be named {:?} - rename one of the nodes they come from",
            pair[0]
        );
    }
    Ok(sections)
}

fn router_lo(router: &RouterConfig) -> Section {
    let (v4, v6): (Vec<_>, Vec<_>) = router
        .router_loopback_addresses
        .iter()
        .map(|p| p.0)
        .partition(|p| p.addr().is_ipv4());
    Section::new(ROUTER_LO, "interface")
        .one("device", LOOPBACK_DEVICE)
        .one("proto", "static")
        .list("ipaddr", v4.iter().map(ToString::to_string))
        .list("ip6addr", v6.iter().map(ToString::to_string))
}

fn interface(name: &str, entry: &InterfaceEntry) -> anyhow::Result<Section> {
    let mut section = Section::new(name, "interface")
        .one("proto", "amneziawg")
        .one("private_key", entry.private_key.expose())
        .one("listen_port", entry.listen_port)
        .list("addresses", entry.addresses.iter().map(|p| p.0.to_string()));
    if let Some(mtu) = entry.mtu {
        section = section.one("mtu", mtu);
    }
    if let Some(fwmark) = entry.fwmark {
        section = section.one("fwmark", fwmark);
    }
    // The fields are named as the handler's options.
    let Yaml::Mapping(obfuscation) = sliplib_yaml::to_value(&entry.obfuscation)? else {
        bail!("the obfuscation of {:?} is not a mapping", entry.name);
    };
    for (key, value) in obfuscation {
        let key = key
            .as_str()
            .context("an obfuscation field without a name")?;
        let value = match value {
            Yaml::Bool(on) => if on { "on" } else { "off" }.to_owned(),
            Yaml::Number(n) => n.to_string(),
            Yaml::String(s) => s,
            other => bail!(
                "the obfuscation field {key} of {:?} is {other:?}",
                entry.name
            ),
        };
        section = section.one(key, value);
    }
    Ok(section)
}

fn peer_section(interface: &str, peer: &PeerEntry) -> Section {
    let mut section = Section::new(
        &format!("{interface}_peer"),
        &format!("amneziawg_{interface}"),
    )
    .one("public_key", &peer.public_key)
    .one("description", &peer.name)
    .list(
        "allowed_ips",
        peer.allowed_ips.iter().map(|p| p.0.to_string()),
    )
    .one("route_allowed_ips", 0);
    if let Some(endpoint) = &peer.endpoint {
        section = section
            .one("endpoint_host", endpoint.host())
            .one("endpoint_port", endpoint.port());
    }
    if let Some(keepalive) = &peer.persistent_keepalive {
        section = section.one("persistent_keepalive", keepalive);
    }
    section
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{configs, network, text};
    use sliplib_config::Obfuscation;
    use sliplib_config::v2::Platform;
    use sliplib_secrets::wireguard::fixture_key;
    use sliplib_tool::test_support::TwoNodes;

    fn one(section: &Section, option: &str) -> Option<String> {
        section.options.iter().find_map(|(o, v)| match v {
            Value::One(v) if o == option => Some(v.clone()),
            _ => None,
        })
    }

    fn list(section: &Section, option: &str) -> Vec<String> {
        section
            .options
            .iter()
            .find_map(|(o, v)| match v {
                Value::List(v) if o == option => Some(v.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    fn named<'a>(sections: &'a [Section], name: &str) -> &'a Section {
        sections.iter().find(|s| s.name == name).unwrap()
    }

    #[test]
    fn the_loopbacks_go_on_lo() {
        let (awg, router) = network("wireguard: {port: 51820}");
        let sections = desired_network(&awg, &router).unwrap();
        let interface = named(&sections, "router_lo");
        assert_eq!(interface.kind, "interface");
        assert_eq!(one(interface, "device").as_deref(), Some("lo"));
        assert_eq!(one(interface, "proto").as_deref(), Some("static"));
        assert_eq!(list(interface, "ipaddr"), ["198.51.100.2/32"]);
        assert_eq!(list(interface, "ip6addr"), ["3fff::2/128", "fe80::2/64"]);
    }

    #[test]
    fn a_link_is_an_amneziawg_interface_named_without_dashes_and_its_peer() {
        let (mut awg, router) = network("wireguard: {port: 51820}");
        awg.interfaces[0].fwmark = Some(81);
        let sections = desired_network(&awg, &router).unwrap();
        let interface = named(&sections, "mesh_node_a");
        assert_eq!(interface.kind, "interface");
        assert_eq!(one(interface, "proto").as_deref(), Some("amneziawg"));
        assert_eq!(one(interface, "private_key"), Some(fixture_key("node-b")));
        assert_eq!(one(interface, "listen_port").as_deref(), Some("51820"));
        assert_eq!(list(interface, "addresses"), ["fe80::2/64"]);
        assert!(one(interface, "mtu").is_some());
        assert_eq!(one(interface, "fwmark").as_deref(), Some("81"));
        let peer = named(&sections, "mesh_node_a_peer");
        assert_eq!(peer.kind, "amneziawg_mesh_node_a");
        assert_eq!(
            one(peer, "public_key").as_ref(),
            Some(&awg.interfaces[0].peers[0].public_key)
        );
        assert_eq!(one(peer, "description").as_deref(), Some("node-a"));
        assert_eq!(list(peer, "allowed_ips"), ["0.0.0.0/0", "::/0"]);
        assert_eq!(one(peer, "route_allowed_ips").as_deref(), Some("0"));
        assert_eq!(one(peer, "endpoint_host").as_deref(), Some("192.0.2.1"));
        assert_eq!(one(peer, "endpoint_port").as_deref(), Some("51820"));
        assert_eq!(one(peer, "persistent_keepalive").as_deref(), Some("25"));
    }

    #[test]
    fn obfuscation_goes_as_the_handler_options_with_switches_as_on_or_off() {
        let (awg, router) = network(
            "amneziawg: {port: 51820, obfuscation: {jc: 4, jmin: 10, jmax: 50, s1: 15, s2: 18, \
             h1: 100-200, h2: 300-400, h3: 500-600, h4: 700-800, i1: '<b 0x1234><r 8>', \
             random_trailers: true}}",
        );
        let sections = desired_network(&awg, &router).unwrap();
        let interface = named(&sections, "mesh_node_a");
        assert_eq!(one(interface, "jc").as_deref(), Some("4"));
        assert_eq!(one(interface, "h1").as_deref(), Some("100-200"));
        assert_eq!(one(interface, "i1").as_deref(), Some("<b 0x1234><r 8>"));
        assert_eq!(one(interface, "random_trailers").as_deref(), Some("on"));
        assert_eq!(one(interface, "disable_cookies").as_deref(), Some("off"));
        let peer = named(&sections, "mesh_node_a_peer");
        assert_eq!(one(peer, "persistent_keepalive").as_deref(), Some("20-30"));
    }

    #[test]
    fn every_option_of_an_interface_is_one_the_handler_reads() {
        let (mut awg, router) = network("wireguard: {port: 51820}");
        awg.interfaces[0].fwmark = Some(81);
        awg.interfaces[0].obfuscation = Obfuscation {
            header_protection_key: Some(fixture_key("header").into()),
            ..Obfuscation::default().as_sent()
        };
        let sections = desired_network(&awg, &router).unwrap();
        let handler = include_str!("../package/amneziawg-tools/files/amneziawg.sh");
        for (option, _) in &named(&sections, "mesh_node_a").options {
            let read = handler.contains(&format!("\"${{config}}\" \"{option}\""))
                || handler
                    .split(|c: char| c.is_whitespace() || c == '"')
                    .any(|word| word.starts_with(&format!("{option}:")));
            // `proto` picks the handler: netifd reads it.
            assert!(read || option == "proto", "{option}");
        }
    }

    #[test]
    fn a_node_name_that_makes_no_section_name_is_refused_naming_the_interface() {
        let (mut awg, router) = network("wireguard: {port: 51820}");
        awg.interfaces[0].name = "mesh-node.a".to_owned();
        let error = desired_network(&awg, &router).unwrap_err().to_string();
        assert!(error.contains("\"mesh-node.a\""), "{error}");
    }

    #[test]
    fn two_links_named_alike_once_dashes_go_are_refused() {
        let nodes = format!(
            "  node_a: {{platform: talos, node_id: 0.0.0.3, underlay: {{wan: {{endpoint: {{ipv4: 192.0.2.3}}}}}}, \
             wireguard: {{private_key: \"{}\"}}}}",
            fixture_key("node_a")
        );
        let text = TwoNodes {
            nodes: &nodes,
            links: "    c-b: {type: wireguard, ends: {node_a: {}, node-b: {}}, wireguard: {port: 51821}}",
            ..TwoNodes::default()
        }
        .text(Platform::OpenWRT);
        let (awg, router) = configs(&text);
        let error = desired_network(&awg, &router).unwrap_err().to_string();
        assert!(error.contains("\"mesh_node_a\""), "{error}");
    }

    #[test]
    fn an_ipv6_endpoint_goes_without_brackets_the_handler_adds_them() {
        let nodes = format!(
            "  node-c: {{platform: talos, node_id: 0.0.0.3, underlay: {{wan: {{endpoint: {{ipv6: \"2001:db8::3\"}}}}}}, \
             wireguard: {{private_key: \"{}\"}}}}",
            fixture_key("node-c")
        );
        let text = TwoNodes {
            nodes: &nodes,
            links: "    c-b: {type: wireguard, ends: {node-c: {}, node-b: {}}, wireguard: {port: 51821}}",
            ..TwoNodes::default()
        }
        .text(Platform::OpenWRT);
        let (awg, router) = configs(&text);
        let sections = desired_network(&awg, &router).unwrap();
        let peer = named(&sections, "mesh_node_c_peer");
        assert_eq!(one(peer, "endpoint_host").as_deref(), Some("2001:db8::3"));
        assert_eq!(one(peer, "endpoint_port").as_deref(), Some("51821"));
    }

    #[test]
    fn the_prefix_of_the_sections_is_the_links_one_without_dashes() {
        let (awg, _) = network("wireguard: {port: 51820}");
        assert_eq!(prefix(&awg), "mesh_");
    }

    #[test]
    fn the_tool_owns_its_amneziawg_interfaces_their_peers_and_router_lo() {
        let section = |name: &str, kind: &str, proto: Option<&str>| Section {
            name: name.to_owned(),
            kind: kind.to_owned(),
            options: proto
                .map(|p| vec![("proto".to_owned(), Value::One(p.to_owned()))])
                .unwrap_or_default(),
        };
        assert!(owns(
            "mesh_",
            &section("mesh_a", "interface", Some("amneziawg"))
        ));
        assert!(owns(
            "mesh_",
            &section("mesh_a_peer", "amneziawg_mesh_a", None)
        ));
        assert!(owns(
            "mesh_",
            &section("@amneziawg_mesh_a[0]", "amneziawg_mesh_a", None)
        ));
        assert!(owns(
            "mesh_",
            &section("router_lo", "interface", Some("static"))
        ));
        assert!(!owns(
            "mesh_",
            &section("mesh_vpn", "interface", Some("wireguard"))
        ));
        assert!(!owns("mesh_", &section("mesh_br", "device", None)));
        assert!(!owns("mesh_", &section("wg_peer", "amneziawg_wg0", None)));
        assert!(!owns("mesh_", &section("lan", "interface", Some("static"))));
    }

    #[test]
    fn a_prefix_that_starts_no_section_name_is_refused_naming_the_prefix() {
        let text = text("wireguard: {port: 51820}")
            .replace("interface_prefix: mesh-", "interface_prefix: 2nd-");
        let (awg, router) = configs(&text);
        let error = desired_network(&awg, &router).unwrap_err().to_string();
        assert!(error.contains("mesh.interface_prefix \"2nd-\""), "{error}");
    }
}
