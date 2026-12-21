//! The node's `/etc/bird.conf`, rendered from this tool's own template. Pure: no device here.

use crate::uci::LOOPBACK_DEVICE;
use anyhow::Context as _;
use minijinja::syntax::SyntaxConfig;
use minijinja::value::Serde;
use minijinja::{AutoEscape, Environment, UndefinedBehavior};
use serde::Serialize;
use similar::TextDiff;
use sliplib_config::router::{
    AnnounceEntry, BfdSettings, InterfacePattern, OspfSettings, RouterConfig,
};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::num::NonZeroU32;

pub const PATH: &str = "/etc/bird.conf";

/// The file as it is, refusing a router without BIRD.
pub const READ_COMMAND: &str = "[ -f /etc/bird.conf ] || \
    { echo '/etc/bird.conf is missing - install the bird3 and bird3c packages' >&2; exit 1; }; \
    cat /etc/bird.conf";

/// The file from standard input, put in place only once `bird -p` takes it; the reload is BIRD's
/// own reconfiguration, which keeps the sessions whose settings stay.
pub const WRITE_COMMAND: &str = "new=/etc/bird.conf.slipmesh; cat > \"$new\" && \
    { bird -p -c \"$new\" || { rm -f \"$new\"; exit 1; }; } && \
    mv \"$new\" /etc/bird.conf && /etc/init.d/bird reload";

const TEMPLATE: &str = include_str!("../templates/bird.conf.j2");

pub fn render(router: &RouterConfig) -> anyhow::Result<String> {
    let mut env = Environment::new();
    // A value left out is an error, not a hole in a config that then loads.
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    env.set_auto_escape_callback(|_| AutoEscape::None);
    env.set_syntax(
        SyntaxConfig::builder()
            .keep_trailing_newline(true)
            .build()?,
    );
    env.render_str(TEMPLATE, Serde(Context::new(router)))
        .context("failed to render bird.conf")
}

/// A BIRD symbol takes letters, digits and `_`; the template puts a prefix before it.
fn protocol_id(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// `+`/`-` lines of what changes in the file, under a `~` line naming it.
pub fn diff_lines(current: &str, desired: &str) -> Vec<String> {
    if current == desired {
        return Vec::new();
    }
    let diff = TextDiff::from_lines(current, desired);
    let unified = diff.unified_diff().context_radius(1).to_string();
    std::iter::once(format!("~ {PATH}"))
        .chain(unified.lines().map(str::to_owned))
        .collect()
}

/// Quoted for BIRD's `interface`; a pattern holds no `"`.
fn quoted(pattern: &str) -> String {
    format!("\"{pattern}\"")
}

#[derive(Serialize)]
struct Peer {
    protocol_id: String,
    address: Ipv6Addr,
    rr_client: bool,
}

#[derive(Serialize)]
struct Direct {
    protocol_id: String,
    pattern: String,
}

#[derive(Serialize)]
struct Context<'a> {
    /// Also the source of every IPv4 route BIRD installs: a mesh link has no IPv4 address.
    loopback: Ipv4Addr,
    /// The source of the iBGP sessions: OSPFv3 carries IPv6 alone.
    ipv6_loopback: Ipv6Addr,
    as_number: NonZeroU32,
    loopback_iface: &'static str,
    /// The links' interfaces go by their UCI sections, which hold no `-`.
    ospf_interfaces: Vec<String>,
    bgp_peers: Vec<Peer>,
    announce: &'a [AnnounceEntry],
    /// Each with `+`: the network and everything more specific.
    learn: Vec<String>,
    direct_interfaces: Vec<Direct>,
    bfd: Option<&'a BfdSettings>,
    ospf: OspfSettings,
}

impl<'a> Context<'a> {
    fn new(router: &'a RouterConfig) -> Self {
        let loopbacks = router.node.loopback_addresses;
        Self {
            loopback: loopbacks.ipv4.0.addr(),
            ipv6_loopback: loopbacks.ipv6.0.addr(),
            as_number: router.bgp_as,
            loopback_iface: LOOPBACK_DEVICE,
            ospf_interfaces: router
                .ospf_interfaces
                .iter()
                .map(|p| quoted(&p.as_str().replace('-', "_")))
                .collect(),
            bgp_peers: router
                .bgp_peers
                .iter()
                .map(|p| Peer {
                    protocol_id: protocol_id(&p.name),
                    address: p.address,
                    rr_client: p.rr_client,
                })
                .collect(),
            announce: &router.announce,
            learn: router
                .learn
                .iter()
                .map(|net| format!("{}+", net.0))
                .collect(),
            direct_interfaces: router
                .direct_interfaces
                .iter()
                .map(|p: &InterfacePattern| Direct {
                    protocol_id: protocol_id(p.as_str()),
                    pattern: quoted(p.as_str()),
                })
                .collect(),
            bfd: router.bfd.as_ref(),
            ospf: router.ospf,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::network;

    fn router_with_every_branch() -> RouterConfig {
        let (_, mut router) = network("wireguard: {port: 51820}");
        router.bfd = Some(
            sliplib_yaml::from_str("{min_rx_ms: 300, min_tx_ms: 300, multiplier: 5}").unwrap(),
        );
        router.announce = sliplib_yaml::from_str("[{net: 203.0.113.0/24}]").unwrap();
        router.learn = sliplib_yaml::from_str("[198.18.0.0/15]").unwrap();
        router.direct_interfaces = sliplib_yaml::from_str("[br-lan]").unwrap();
        router.bgp_peers[0].rr_client = true;
        router
    }

    #[test]
    fn every_branch_of_the_template_renders_from_the_router_config() {
        let conf = render(&router_with_every_branch()).unwrap();
        for line in [
            "protocol bgp ibgp6_node_a {",
            "    rr client;",
            "    route 203.0.113.0/24 via \"lo\";",
            "            if net ~ [ 198.18.0.0/15+ ] then accept;",
            "    learn all;",
            "protocol direct direct_br_lan {",
            "    interface \"br-lan\";",
            "    interface \"mesh_*\" {",
            "        min rx interval 300 ms;",
            "        interface \"mesh_*\" { type ptp; hello 10; dead 40; cost 10; bfd on; };",
        ] {
            assert!(conf.lines().any(|l| l == line), "{line:?} in\n{conf}");
        }
    }

    #[test]
    fn a_changed_file_shows_its_changed_lines_under_its_name_and_an_unchanged_one_nothing() {
        assert_eq!(
            diff_lines("a\nb\nc\n", "a\nB\nc\n"),
            [
                "~ /etc/bird.conf",
                "@@ -1,3 +1,3 @@",
                " a",
                "-b",
                "+B",
                " c"
            ]
        );
        assert!(diff_lines("a\n", "a\n").is_empty());
    }

    #[test]
    fn the_mesh_links_go_by_their_openwrt_names_and_the_loopbacks_on_lo() {
        let (_, router) = network("wireguard: {port: 51820}");
        let conf = render(&router).unwrap();
        assert!(conf.contains("router id 198.51.100.2;"), "{conf}");
        assert!(conf.contains("interface \"mesh_*\" { type ptp;"), "{conf}");
        assert!(conf.contains("interface \"lo\" { stub yes; };"), "{conf}");
        assert!(!conf.contains("mesh-"), "{conf}");
    }
}
