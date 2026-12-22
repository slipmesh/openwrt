//! The node's sections of `firewall`: the zone of the links' interfaces and the rule that lets
//! their peers in. Forwardings between that zone and others are the router's own. Pure: no device
//! here.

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

/// The zone takes the links' devices by pattern, so a link added later needs no change here. The
/// rule names every link's port; a node of no links has none.
pub fn desired(awg: &AwgConfig) -> Vec<Section> {
    let zone = Section::new(ZONE, "zone")
        .one("name", ZONE_NAME)
        .list("device", [format!("{}+", uci::prefix(awg))])
        .one("input", "ACCEPT")
        .one("output", "ACCEPT")
        .one("forward", "ACCEPT")
        .one("mtu_fix", 1);
    let ports: BTreeSet<u16> = awg.interfaces.iter().map(|i| i.listen_port).collect();
    if ports.is_empty() {
        return vec![zone];
    }
    let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
    let rule = Section::new(LINKS_RULE, "rule")
        .one("name", "Allow-slipmesh-links")
        .one("src", WAN)
        .one("proto", "udp")
        .one("dest_port", ports.join(" "))
        .one("target", "ACCEPT");
    vec![zone, rule]
}

pub fn owns(section: &Section) -> bool {
    section.name == ZONE || section.name == LINKS_RULE
}

/// fw4 skips a rule from a zone that is not there, and its check passes, leaving the links' ports
/// shut: refused before the commit.
pub fn check_zones(current: &[Section]) -> anyhow::Result<()> {
    if !current
        .iter()
        .any(|s| s.kind == "zone" && s.value("name") == Some(WAN))
    {
        bail!(
            "the router's firewall has no zone `{WAN}`, which the rule for the links' ports opens them from - add it"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::parse_show;
    use crate::test_support::network;

    fn named<'a>(sections: &'a [Section], name: &str) -> &'a Section {
        sections.iter().find(|s| s.name == name).unwrap()
    }

    #[test]
    fn the_links_interfaces_are_one_trusted_zone_and_their_ports_open_from_wan() {
        let (awg, _) = network("wireguard: {port: 51820}");
        let sections = desired(&awg);
        let zone = named(&sections, ZONE);
        assert_eq!(zone.kind, "zone");
        for (option, value) in [
            ("name", "mesh"),
            ("device", "mesh_+"),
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
            ("dest_port", "51820"),
            ("target", "ACCEPT"),
        ] {
            assert_eq!(rule.value(option), Some(value), "{option}");
        }
        assert_eq!(sections.len(), 2);
    }

    #[test]
    fn the_tool_owns_its_zone_and_rule_and_nothing_else() {
        let (awg, _) = network("wireguard: {port: 51820}");
        assert!(desired(&awg).iter().all(owns));
        let current = parse_show(
            "firewall",
            "firewall.@zone[0]=zone\nfirewall.@zone[0].name='lan'\nfirewall.lan_rule=rule\n",
        )
        .unwrap();
        assert!(!current.iter().any(owns));
    }

    #[test]
    fn a_router_of_no_wan_zone_is_refused_naming_it() {
        let zones = |text: &str| parse_show("firewall", text).unwrap();
        assert!(
            check_zones(&zones(
                "firewall.@zone[1]=zone\nfirewall.@zone[1].name='wan'\n"
            ))
            .is_ok()
        );
        let error = check_zones(&zones("firewall.@zone[0]=zone\nfirewall.@zone[0].name='lan'\nfirewall.wan=rule\nfirewall.wan.name='wan'\n"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("`wan`"), "{error}");
    }
}
