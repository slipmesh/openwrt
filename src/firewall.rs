//! The node's sections of `firewall`: the zone of the links' interfaces, forwarding to and from
//! `lan`, and the rule that lets their peers in. Pure: no device here.

use crate::uci::{self, Section};
use anyhow::bail;
use sliplib_config::awg::AwgConfig;
use std::collections::BTreeSet;

pub const CONFIG: &str = "firewall";

/// The section of the zone, and the zone's name.
pub const ZONE: &str = "slipmesh";
pub const ZONE_NAME: &str = "mesh";
pub const LINKS_RULE: &str = "slipmesh_links";
const WAN: &str = "wan";
const LAN: &str = "lan";
pub const FROM_LAN: &str = "slipmesh_from_lan";
pub const TO_LAN: &str = "slipmesh_to_lan";

/// The zone takes the devices of the links' interfaces in `network`, the desired sections of
/// `network`, by name: a pattern would take in another's interface of the prefix. The rule names
/// every link's port; a node of no links has none.
pub fn desired(awg: &AwgConfig, network: &[Section]) -> Vec<Section> {
    let forwarding = |name: &str, src: &str, dest: &str| {
        Section::new(name, "forwarding")
            .one("src", src)
            .one("dest", dest)
    };
    let zone = Section::new(ZONE, "zone")
        .one("name", ZONE_NAME)
        .list(
            "device",
            network
                .iter()
                .filter(|s| uci::is_link(s))
                .map(|s| s.name.clone()),
        )
        .one("input", "ACCEPT")
        .one("output", "ACCEPT")
        .one("forward", "ACCEPT")
        .one("mtu_fix", 1);
    let ports: BTreeSet<u16> = awg.interfaces.iter().map(|i| i.listen_port).collect();
    let mut sections = vec![
        zone,
        forwarding(FROM_LAN, LAN, ZONE_NAME),
        forwarding(TO_LAN, ZONE_NAME, LAN),
    ];
    if ports.is_empty() {
        return sections;
    }
    let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
    let rule = Section::new(LINKS_RULE, "rule")
        .one("name", "Allow-slipmesh-links")
        .one("src", WAN)
        .one("proto", "udp")
        .one("dest_port", ports.join(" "))
        .one("target", "ACCEPT");
    sections.push(rule);
    sections
}

/// By name and kind: one of another kind under a name of the tool's stops the plan.
pub fn owns(section: &Section) -> bool {
    [
        (ZONE, "zone"),
        (LINKS_RULE, "rule"),
        (FROM_LAN, "forwarding"),
        (TO_LAN, "forwarding"),
    ]
    .contains(&(section.name.as_str(), section.kind.as_str()))
}

/// Fails when fw4 refuses the router's firewall as it stands: every write after it would fail its
/// check, bird.conf's included.
pub const CHECK_COMMAND: &str = "errors=$(fw4 check 2>&1) || { \
    printf '%s\\n' 'the firewall fails `fw4 check` as it stands - fix it first:' \"$errors\" >&2; \
    exit 1; }";

/// fw4 skips a rule or a forwarding naming a zone that is not there, and its check passes, leaving
/// the links' ports or `lan` shut: refused before the commit.
pub fn check_zones(current: &[Section]) -> anyhow::Result<()> {
    for (zone, needed_by) in [
        (WAN, "the rule for the links' ports opens them from"),
        (LAN, "the mesh forwards to and from"),
    ] {
        if !current
            .iter()
            .any(|s| s.kind == "zone" && s.value("name") == Some(zone))
        {
            bail!("the router's firewall has no zone `{zone}`, which {needed_by} - add it");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{parse_show, plan};
    use crate::test_support::network;
    use crate::uci::{Value, desired_network};
    use sliplib_config::awg::AwgConfig;

    fn firewall_of(awg: &AwgConfig) -> Vec<Section> {
        let (_, router) = network("wireguard: {port: 51820}");
        desired(awg, &desired_network(awg, &router).unwrap())
    }

    fn named<'a>(sections: &'a [Section], name: &str) -> &'a Section {
        sections.iter().find(|s| s.name == name).unwrap()
    }

    #[test]
    fn the_links_are_one_trusted_zone_forwarding_to_and_from_lan_and_their_ports_open_from_wan() {
        let (mut awg, _) = network("wireguard: {port: 51820}");
        let (mut other, _) = network("wireguard: {port: 51821}");
        other.interfaces[0].name = "mesh-node-c".to_owned();
        awg.interfaces.append(&mut other.interfaces);
        let sections = firewall_of(&awg);
        let zone = named(&sections, ZONE);
        assert_eq!(zone.kind, "zone");
        let devices = zone
            .options
            .iter()
            .find(|(o, _)| o == "device")
            .map(|(_, v)| v);
        assert_eq!(
            devices,
            Some(&Value::List(vec![
                "mesh_node_a".to_owned(),
                "mesh_node_c".to_owned()
            ]))
        );
        for (option, value) in [
            ("name", "mesh"),
            ("input", "ACCEPT"),
            ("output", "ACCEPT"),
            ("forward", "ACCEPT"),
            ("mtu_fix", "1"),
        ] {
            assert_eq!(zone.value(option), Some(value), "{option}");
        }
        let rule = named(&sections, LINKS_RULE);
        assert_eq!(rule.kind, "rule");
        for (option, value) in [
            ("src", "wan"),
            ("proto", "udp"),
            ("dest_port", "51820 51821"),
            ("target", "ACCEPT"),
        ] {
            assert_eq!(rule.value(option), Some(value), "{option}");
        }
        for (name, src, dest) in [(FROM_LAN, "lan", "mesh"), (TO_LAN, "mesh", "lan")] {
            let forwarding = named(&sections, name);
            assert_eq!(forwarding.kind, "forwarding");
            assert_eq!(forwarding.value("src"), Some(src), "{name}");
            assert_eq!(forwarding.value("dest"), Some(dest), "{name}");
        }
        assert_eq!(sections.len(), 4);
    }

    #[test]
    fn the_tool_owns_its_sections_by_name_and_kind_and_one_of_another_kind_stops_the_plan() {
        let (awg, _) = network("wireguard: {port: 51820}");
        let wanted = firewall_of(&awg);
        assert!(wanted.iter().all(owns));
        let current = parse_show(
            "firewall",
            "firewall.@zone[0]=zone\nfirewall.@zone[0].name='lan'\nfirewall.slipmesh=rule\n",
        )
        .unwrap();
        assert!(!current.iter().any(owns));
        let error = plan(CONFIG, owns, &current, &wanted)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("firewall.slipmesh is there already, a rule"),
            "{error}"
        );
    }

    #[test]
    fn a_node_of_no_links_has_an_empty_zone_and_no_rule() {
        let (mut awg, _) = network("wireguard: {port: 51820}");
        awg.interfaces.clear();
        let wanted = firewall_of(&awg);
        assert!(!wanted.iter().any(|s| s.name == LINKS_RULE));
        assert_eq!(named(&wanted, ZONE).value("device"), None);
    }

    #[test]
    fn a_firewall_fw4_refuses_as_it_stands_stops_the_run_with_its_errors() {
        let run = |fw4: &str| {
            std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(format!("{fw4}; {CHECK_COMMAND}"))
                .output()
                .unwrap()
        };
        assert!(
            run("fw4() { echo 'Ruleset passes nftables check.'; }")
                .status
                .success()
        );
        let refused = run("fw4() { echo 'Error: redefinition of symbol' >&2; return 1; }");
        assert!(!refused.status.success());
        let errors = String::from_utf8(refused.stderr).unwrap();
        assert!(errors.contains("fw4 check"), "{errors}");
        assert!(errors.contains("redefinition of symbol"), "{errors}");
    }

    #[test]
    fn a_router_missing_the_zone_wan_or_lan_is_refused_naming_it() {
        let zones = |names: &[&str]| {
            let text: String = names
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    format!("firewall.@zone[{i}]=zone\nfirewall.@zone[{i}].name='{name}'\n")
                })
                .chain(["firewall.wan=rule\nfirewall.wan.name='wan'\n".to_owned()])
                .collect();
            parse_show("firewall", &text).unwrap()
        };
        assert!(check_zones(&zones(&["lan", "wan"])).is_ok());
        for (present, missing) in [("lan", "`wan`"), ("wan", "`lan`")] {
            let error = check_zones(&zones(&[present])).unwrap_err().to_string();
            assert!(error.contains(missing), "{error}");
        }
    }
}
