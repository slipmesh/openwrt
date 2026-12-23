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

/// The file from standard input, put in place only once `bird -p` takes it, and loaded with
/// `birdc configure`, which keeps the sessions whose settings stay. A config BIRD does not load is
/// replaced by the old one, so the next run still sees the change: the service's own reload exits
/// with 0 when BIRD is not even running.
pub const WRITE_COMMAND: &str = "new=/etc/bird.conf.slipmesh; old=/etc/bird.conf.slipmesh-old; \
    cat > \"$new\" || exit 1; \
    bird -p -c \"$new\" || { rm -f \"$new\"; exit 1; }; \
    cp -p /etc/bird.conf \"$old\" && mv \"$new\" /etc/bird.conf || { rm -f \"$new\" \"$old\"; exit 1; }; \
    out=$(birdc configure 2>&1); \
    case \"$out\" in *Reconfigured*|*'Reconfiguration in progress'*) rm -f \"$old\" ;; \
    *) mv \"$old\" /etc/bird.conf; \
    printf '%s\\n' 'BIRD did not load the new bird.conf, and the old one is back:' \"$out\" >&2; \
    exit 1 ;; esac";

const TEMPLATE: &str = include_str!("../templates/bird.conf.j2");

pub fn render(router: &RouterConfig, links: &str) -> anyhow::Result<String> {
    let mut env = Environment::new();
    // A value left out is an error, not a hole in a config that then loads.
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    env.set_auto_escape_callback(|_| AutoEscape::None);
    env.set_syntax(
        SyntaxConfig::builder()
            .keep_trailing_newline(true)
            .build()?,
    );
    env.render_str(TEMPLATE, Serde(Context::new(router, links)))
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

/// Quoted for BIRD's `interface`; a pattern holds no `"`. A pattern under the links' prefix goes
/// by the UCI names of their interfaces, which hold no `-`; any other is a device's own name.
fn device(pattern: &InterfacePattern, links: &str) -> String {
    let pattern = pattern.as_str();
    if pattern.starts_with(links) {
        format!("\"{}\"", pattern.replace('-', "_"))
    } else {
        format!("\"{pattern}\"")
    }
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
    fn new(router: &'a RouterConfig, links: &str) -> Self {
        let loopbacks = router.node.loopback_addresses;
        Self {
            loopback: loopbacks.ipv4.0.addr(),
            ipv6_loopback: loopbacks.ipv6.0.addr(),
            as_number: router.bgp_as,
            loopback_iface: LOOPBACK_DEVICE,
            ospf_interfaces: router
                .ospf_interfaces
                .iter()
                .map(|p| device(p, links))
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
                    pattern: device(p, links),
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
    use crate::test_support::{configs, network, text};
    use sliplib_config::router::BgpPeerEntry;

    fn router_with_every_branch() -> RouterConfig {
        let (_, mut router) = network("wireguard: {port: 51820}");
        router.bfd = Some(
            sliplib_yaml::from_str("{min_rx_ms: 300, min_tx_ms: 400, multiplier: 5}").unwrap(),
        );
        router.announce = sliplib_yaml::from_str("[{net: 203.0.113.0/24}]").unwrap();
        router.learn = sliplib_yaml::from_str("[198.18.0.0/15]").unwrap();
        router.direct_interfaces = sliplib_yaml::from_str("[br-lan]").unwrap();
        router.ospf.cost = 20;
        router.bgp_peers[0].rr_client = true;
        router.bgp_peers.push(BgpPeerEntry {
            name: "node-c".to_owned(),
            address: "3fff::3".parse().unwrap(),
            rr_client: false,
        });
        router
    }

    #[test]
    fn every_branch_of_the_template_renders_from_the_router_config() {
        let conf = render(&router_with_every_branch(), "mesh-").unwrap();
        for line in [
            "router id 198.51.100.2;",
            "    interface \"lo\";",
            "        interface \"lo\" { stub yes; };",
            "                krt_prefsrc = 198.51.100.2;",
            "protocol bgp ibgp6_node_a {",
            "    local 3fff::2 as 64496;",
            "    neighbor 3fff::1 as 64496;",
            "            bgp_next_hop = 3fff::2;",
            "    route 203.0.113.0/24 via \"lo\";",
            "            if net ~ [ 198.18.0.0/15+ ] then accept;",
            "    learn all;",
            "protocol direct direct_br_lan {",
            "    interface \"br-lan\";",
            "    interface \"mesh_*\" {",
            "        min rx interval 300 ms;",
            "        min tx interval 400 ms;",
            "        multiplier 5;",
            "        interface \"mesh_*\" { type ptp; hello 10; dead 40; cost 20; bfd on; };",
        ] {
            assert!(conf.lines().any(|l| l == line), "{line:?} in\n{conf}");
        }
        assert_eq!(conf.matches("\n    rr client;\n").count(), 1, "{conf}");
    }

    #[test]
    fn a_pattern_of_the_links_goes_by_its_uci_name_in_both_lists_and_any_other_as_written() {
        let text = text("wireguard: {port: 51820}").replace(
            "  loopback: {",
            "  tunnel: {ipv4: 198.18.0.0/24}\n  loopback: {",
        );
        let (_, mut router) = configs(&text);
        router
            .direct_interfaces
            .insert(0, sliplib_yaml::from_str("br-lan").unwrap());
        router
            .ospf_interfaces
            .push(sliplib_yaml::from_str("br-lan").unwrap());
        let conf = render(&router, "mesh-").unwrap();
        for line in [
            "protocol direct direct_br_lan {",
            "protocol direct direct_mesh__ {",
            "    interface \"mesh_*\";",
            "        interface \"mesh_*\" { type ptp; hello 10; dead 40; cost 10; };",
            "        interface \"br-lan\" { type ptp; hello 10; dead 40; cost 10; };",
        ] {
            assert!(conf.lines().any(|l| l == line), "{line:?} in\n{conf}");
        }
        assert_eq!(conf.matches("\"br-lan\"").count(), 2, "{conf}");
        assert!(!conf.contains("mesh-"), "{conf}");
    }

    /// `WRITE_COMMAND` over a file of its own, `bird -p` and `birdc` given by `tools`: its exit,
    /// standard error, the file's text and whether a file of its own stayed beside it.
    fn written_with(tools: &str) -> (bool, String, String, bool) {
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("bird.conf");
        std::fs::write(&conf, "old\n").unwrap();
        let command = WRITE_COMMAND.replace(PATH, conf.to_str().unwrap());
        let mut child = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("{tools}; {command}"))
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), b"new\n").unwrap();
        let output = child.wait_with_output().unwrap();
        let left = std::fs::read_dir(dir.path()).unwrap().count() > 1;
        (
            output.status.success(),
            String::from_utf8(output.stderr).unwrap(),
            std::fs::read_to_string(&conf).unwrap(),
            left,
        )
    }

    #[test]
    fn a_file_bird_takes_stays_one_it_refuses_never_lands_and_one_it_cannot_load_is_put_back() {
        for reply in ["Reconfigured", "Reconfiguration in progress"] {
            let taken = written_with(&format!("bird() {{ :; }}; birdc() {{ echo '{reply}'; }}"));
            assert_eq!(taken, (true, String::new(), "new\n".to_owned(), false));
        }

        let (success, errors, text, left) = written_with(
            "bird() { echo 'syntax error' >&2; return 1; }; birdc() { echo Reconfigured; }",
        );
        assert_eq!((success, text.as_str(), left), (false, "old\n", false));
        assert!(errors.contains("syntax error"), "{errors}");

        let (success, errors, text, left) = written_with(
            "bird() { :; }; birdc() { echo 'Unable to connect to server control socket'; return 1; }",
        );
        assert_eq!((success, text.as_str(), left), (false, "old\n", false));
        assert!(errors.contains("Unable to connect"), "{errors}");

        let (success, errors, text, _) =
            written_with("bird() { :; }; birdc() { echo 'Reconfiguration failed'; }");
        assert_eq!((success, text.as_str()), (false, "old\n"));
        assert!(errors.contains("Reconfiguration failed"), "{errors}");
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
}
