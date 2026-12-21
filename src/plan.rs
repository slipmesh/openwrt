//! What to change in `network`: the router's sections, read from `uci show`, against the desired
//! ones, and the commands that make the change. Only sections the tool owns are touched. Pure: no
//! router here.

use crate::uci::{Section, Value, owns};
use anyhow::{Context, bail};
use std::collections::BTreeMap;

const CONFIG: &str = "network";
const REDACTED: [&str; 3] = ["private_key", "preshared_key", "header_protection_key"];

/// Reads `network`, refusing one that holds changes nobody committed: the commit would take them
/// along.
pub const READ_COMMAND: &str = "changes=$(uci changes network) || exit 1; \
    if [ -n \"$changes\" ]; then \
    printf '%s\\n' 'network holds changes nobody committed - commit or revert them first:' \"$changes\" >&2; \
    exit 1; fi; uci -q show network";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub add: Vec<Section>,
    pub update: Vec<Section>,
    pub remove: Vec<String>,
}

/// A command for the router's shell and the batch it reads on its standard input.
#[derive(Debug, PartialEq, Eq)]
pub struct Write {
    pub command: String,
    pub batch: String,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.add.is_empty() && self.update.is_empty() && self.remove.is_empty()
    }

    /// `+`, `~` and `-` lines, keys redacted.
    pub fn diff_lines(&self) -> Vec<String> {
        let shown = |s: &Section| {
            let options: Vec<String> = s
                .options
                .iter()
                .filter_map(|(option, value)| {
                    let shown = match value {
                        _ if REDACTED.contains(&option.as_str()) => "<redacted>".to_owned(),
                        Value::One(v) => v.clone(),
                        Value::List(v) if v.is_empty() => return None,
                        Value::List(v) => v.join(" "),
                    };
                    Some(format!("{option}={shown}"))
                })
                .collect();
            format!("{CONFIG}.{} ({}): {}", s.name, s.kind, options.join(", "))
        };
        let added = self.add.iter().map(|s| format!("+ {}", shown(s)));
        let updated = self.update.iter().map(|s| format!("~ {}", shown(s)));
        let removed = self.remove.iter().map(|name| format!("- {CONFIG}.{name}"));
        added.chain(updated).chain(removed).collect()
    }

    /// What changes the router, unless the run only checks or nothing differs.
    ///
    /// `uci batch` exits with 0 when a command in it fails, so any output is taken for a failure
    /// and its changes reverted before the commit. The reload and `ifup` run detached from the
    /// session: an `ifup` of the link the session itself goes through takes the link down.
    pub fn write(&self, check: bool) -> Option<Write> {
        if check || self.is_empty() {
            return None;
        }
        let ifup: String = self
            .restarted()
            .iter()
            .map(|i| format!("; ifup {i}"))
            .collect();
        Some(Write {
            command: format!(
                "errors=$(uci batch 2>&1) && [ -z \"$errors\" ] || \
                 {{ uci revert {CONFIG}; printf '%s\\n' \"$errors\" >&2; exit 1; }}; \
                 uci commit {CONFIG} && \
                 start-stop-daemon -S -b -x /bin/sh -- -c '/etc/init.d/network reload{ifup}'"
            ),
            batch: self.batch(),
        })
    }

    /// A changed section is written anew.
    fn batch(&self) -> String {
        let mut batch = String::new();
        for name in self
            .remove
            .iter()
            .chain(self.update.iter().map(|s| &s.name))
        {
            batch.push_str(&format!("delete {CONFIG}.{name}\n"));
        }
        for section in self.add.iter().chain(&self.update) {
            batch.push_str(&format!("set {CONFIG}.{}={}\n", section.name, section.kind));
            for (option, value) in &section.options {
                let (verb, values) = match value {
                    Value::One(v) => ("set", std::slice::from_ref(v)),
                    Value::List(v) => ("add_list", v.as_slice()),
                };
                for value in values {
                    let value = value.replace('\'', r"'\''");
                    batch.push_str(&format!(
                        "{verb} {CONFIG}.{}.{option}='{value}'\n",
                        section.name
                    ));
                }
            }
        }
        batch
    }

    /// The interfaces neither added nor changed whose peer changes: `network reload` applies a
    /// change of an interface section and no other.
    fn restarted(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .update
            .iter()
            .chain(&self.add)
            .filter_map(|s| s.kind.strip_prefix("amneziawg_"))
            .filter(|name| !self.add.iter().chain(&self.update).any(|s| s.name == *name))
            .map(str::to_owned)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }
}

/// Options as compared: a one-value option and a one-value list print alike in `uci show`.
fn comparable(section: &Section) -> (&str, BTreeMap<&str, Vec<&str>>) {
    let options = section
        .options
        .iter()
        .filter_map(|(option, value)| {
            let values: Vec<&str> = match value {
                Value::One(v) => vec![v.as_str()],
                Value::List(v) => v.iter().map(String::as_str).collect(),
            };
            (!values.is_empty()).then_some((option.as_str(), values))
        })
        .collect();
    (section.kind.as_str(), options)
}

pub fn plan(prefix: &str, current: &[Section], desired: &[Section]) -> anyhow::Result<Plan> {
    let mut plan = Plan::default();
    for want in desired {
        match current.iter().find(|have| have.name == want.name) {
            None => plan.add.push(want.clone()),
            Some(have) if !owns(prefix, have) => bail!(
                "{CONFIG}.{} is there already, a {} this tool does not own - rename it, or the node it would take the name of",
                have.name,
                have.kind
            ),
            Some(have) if comparable(have) != comparable(want) => plan.update.push(want.clone()),
            Some(_) => {}
        }
    }
    plan.remove = current
        .iter()
        .filter(|have| owns(prefix, have))
        .filter(|have| !desired.iter().any(|want| want.name == have.name))
        .map(|have| have.name.clone())
        .collect();
    Ok(plan)
}

/// The output of `uci -q show network`: `network.<name>=<kind>` opens a section, and each of
/// `network.<name>.<option>='<value>' ['<value>'...]` gives one of its options. A section of no
/// name shows as `@<kind>[<n>]`. A value holding a new line goes on over the lines that follow.
pub fn parse_show(output: &str) -> anyhow::Result<Vec<Section>> {
    let mut records: Vec<String> = Vec::new();
    for line in output.lines() {
        match records.last_mut() {
            Some(last) if !(line.starts_with(&format!("{CONFIG}.")) && line.contains('=')) => {
                last.push('\n');
                last.push_str(line);
            }
            _ => records.push(line.to_owned()),
        }
    }
    let mut sections: Vec<Section> = Vec::new();
    for line in &records {
        let (path, value) = line
            .split_once('=')
            .with_context(|| format!("`uci show` printed {line:?}, which has no `=`"))?;
        let path = path
            .strip_prefix(&format!("{CONFIG}."))
            .with_context(|| format!("`uci show` printed {line:?}, outside {CONFIG}"))?;
        match path.split_once('.') {
            None => sections.push(Section {
                name: path.to_owned(),
                kind: value.to_owned(),
                options: Vec::new(),
            }),
            Some((name, option)) => {
                let section = sections
                    .iter_mut()
                    .rfind(|s| s.name == name)
                    .with_context(|| format!("`uci show` printed {line:?} before its section"))?;
                let values = unquote(value)
                    .with_context(|| format!("`uci show` printed {line:?}, badly quoted"))?;
                section
                    .options
                    .push((option.to_owned(), Value::List(values)));
            }
        }
    }
    Ok(sections)
}

/// `'a' 'b'`, a quote inside written `'\''`.
fn unquote(value: &str) -> Option<Vec<String>> {
    let mut values = Vec::new();
    let mut rest = value;
    while !rest.is_empty() {
        let mut current = String::new();
        rest = rest.strip_prefix('\'')?;
        loop {
            let end = rest.find('\'')?;
            current.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            match rest.strip_prefix("\\''") {
                Some(after) => {
                    current.push('\'');
                    rest = after;
                }
                None => break,
            }
        }
        values.push(current);
        rest = rest.strip_prefix(' ').unwrap_or(rest);
    }
    Some(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(name: &str, kind: &str, options: &[(&str, &[&str])]) -> Section {
        Section {
            name: name.to_owned(),
            kind: kind.to_owned(),
            options: options
                .iter()
                .map(|(o, v)| {
                    let value = match v {
                        [one] => Value::One((*one).to_owned()),
                        many => Value::List(many.iter().map(|v| (*v).to_owned()).collect()),
                    };
                    ((*o).to_owned(), value)
                })
                .collect(),
        }
    }

    #[test]
    fn uci_show_parses_into_sections_with_lists_and_quotes() {
        let output = "network.loopback=interface\n\
                      network.loopback.device='lo'\n\
                      network.@device[0]=device\n\
                      network.@device[0].ports='lan1' 'lan2'\n\
                      network.mesh_a=interface\n\
                      network.mesh_a.i1='<b 0x12>'\n\
                      network.mesh_a.description='it'\\''s'\n";
        let sections = parse_show(output).unwrap();
        assert_eq!(sections.len(), 3);
        assert_eq!(sections[1].name, "@device[0]");
        assert_eq!(
            sections[1].options,
            [(
                "ports".to_owned(),
                Value::List(vec!["lan1".into(), "lan2".into()])
            )]
        );
        assert_eq!(
            sections[2].options[1],
            ("description".to_owned(), Value::List(vec!["it's".into()]))
        );
    }

    #[test]
    fn a_line_uci_never_prints_is_refused_quoting_it() {
        let error = parse_show("network.lan.ipaddr='1\n")
            .unwrap_err()
            .to_string();
        assert!(error.contains("network.lan.ipaddr='1"), "{error}");
        assert!(parse_show("firewall.lan=zone\n").is_err());
    }

    #[test]
    fn an_unchanged_section_is_left_and_a_one_value_list_matches_its_option() {
        let current = parse_show(
            "network.mesh_a=interface\nnetwork.mesh_a.proto='amneziawg'\nnetwork.mesh_a.mtu='1420'\n",
        )
        .unwrap();
        let desired = [section(
            "mesh_a",
            "interface",
            &[
                ("proto", &["amneziawg"]),
                ("mtu", &["1420"]),
                ("addresses", &[]),
            ],
        )];
        assert!(plan("mesh_", &current, &desired).unwrap().is_empty());
    }

    #[test]
    fn a_new_section_is_added_a_changed_one_updated_and_a_stale_owned_one_removed() {
        let current = parse_show(
            "network.lan=interface\n\
             network.mesh_vpn=interface\nnetwork.mesh_vpn.proto='wireguard'\n\
             network.mesh_a=interface\nnetwork.mesh_a.proto='amneziawg'\n\
             network.mesh_old=interface\nnetwork.mesh_old.proto='amneziawg'\n",
        )
        .unwrap();
        let desired = [
            section(
                "mesh_a",
                "interface",
                &[("proto", &["amneziawg"]), ("mtu", &["1400"])],
            ),
            section("mesh_b", "interface", &[("proto", &["amneziawg"])]),
        ];
        let plan = plan("mesh_", &current, &desired).unwrap();
        assert_eq!(plan.add, [desired[1].clone()]);
        assert_eq!(plan.update, [desired[0].clone()]);
        assert_eq!(plan.remove, ["mesh_old"]);
    }

    #[test]
    fn a_wanted_section_whose_name_another_one_holds_is_refused_naming_it() {
        let current =
            parse_show("network.mesh_vpn=interface\nnetwork.mesh_vpn.proto='wireguard'\n").unwrap();
        let desired = [section(
            "mesh_vpn",
            "interface",
            &[("proto", &["amneziawg"])],
        )];
        let error = plan("mesh_", &current, &desired).unwrap_err().to_string();
        assert!(error.contains("network.mesh_vpn"), "{error}");
    }

    #[test]
    fn a_value_holding_a_new_line_goes_on_over_the_lines_that_follow() {
        let sections = parse_show(
            "network.lan=interface\nnetwork.lan.description='one\ntwo=2'\nnetwork.lan.proto='static'\n",
        )
        .unwrap();
        assert_eq!(sections[0].value("description"), Some("one\ntwo=2"));
        assert_eq!(sections[0].value("proto"), Some("static"));
    }

    #[test]
    fn the_batch_writes_a_changed_section_anew_and_a_quote_as_uci_reads_it() {
        let plan = Plan {
            add: vec![section("mesh_b", "interface", &[("i1", &["a'b"])])],
            update: vec![section(
                "mesh_a",
                "interface",
                &[("addresses", &["fe80::2/64", "198.51.100.9/32"])],
            )],
            remove: vec!["mesh_old".into()],
        };
        assert_eq!(
            plan.batch(),
            "delete network.mesh_old\n\
             delete network.mesh_a\n\
             set network.mesh_b=interface\n\
             set network.mesh_b.i1='a'\\''b'\n\
             set network.mesh_a=interface\n\
             add_list network.mesh_a.addresses='fe80::2/64'\n\
             add_list network.mesh_a.addresses='198.51.100.9/32'\n"
        );
    }

    #[test]
    fn a_write_commits_only_a_clean_batch_and_reloads_detached_and_a_check_writes_nothing() {
        let plan = Plan {
            update: vec![section("mesh_a_peer", "amneziawg_mesh_a", &[])],
            ..Plan::default()
        };
        assert_eq!(plan.write(true), None);
        assert_eq!(Plan::default().write(false), None);
        let write = plan.write(false).unwrap();
        assert_eq!(write.batch, plan.batch());
        assert_eq!(
            write.command,
            "errors=$(uci batch 2>&1) && [ -z \"$errors\" ] || \
             { uci revert network; printf '%s\\n' \"$errors\" >&2; exit 1; }; \
             uci commit network && \
             start-stop-daemon -S -b -x /bin/sh -- -c '/etc/init.d/network reload; ifup mesh_a'"
        );
    }

    #[test]
    fn a_plan_of_one_change_of_any_kind_is_not_empty() {
        let a = || section("mesh_a", "interface", &[]);
        assert!(Plan::default().is_empty());
        assert!(
            !Plan {
                add: vec![a()],
                ..Plan::default()
            }
            .is_empty()
        );
        assert!(
            !Plan {
                update: vec![a()],
                ..Plan::default()
            }
            .is_empty()
        );
        assert!(
            !Plan {
                remove: vec!["mesh_a".into()],
                ..Plan::default()
            }
            .is_empty()
        );
    }

    #[test]
    fn the_diff_redacts_keys_and_leaves_out_empty_lists() {
        let plan = Plan {
            add: vec![section(
                "mesh_b",
                "interface",
                &[
                    ("private_key", &["secret"]),
                    ("addresses", &[]),
                    ("mtu", &["1400"]),
                ],
            )],
            update: vec![section(
                "mesh_a_peer",
                "amneziawg_mesh_a",
                &[
                    ("public_key", &["pub"]),
                    ("allowed_ips", &["0.0.0.0/0", "::/0"]),
                ],
            )],
            remove: vec!["mesh_old".into()],
        };
        assert_eq!(
            plan.diff_lines(),
            [
                "+ network.mesh_b (interface): private_key=<redacted>, mtu=1400",
                "~ network.mesh_a_peer (amneziawg_mesh_a): public_key=pub, allowed_ips=0.0.0.0/0 ::/0",
                "- network.mesh_old",
            ]
        );
    }

    #[test]
    fn an_interface_whose_peer_alone_changes_is_restarted() {
        let plan = Plan {
            add: vec![
                section("mesh_c", "interface", &[]),
                section("mesh_c_peer", "amneziawg_mesh_c", &[]),
                section("mesh_b_peer", "amneziawg_mesh_b", &[]),
            ],
            update: vec![
                section("mesh_a", "interface", &[]),
                section("mesh_a_peer", "amneziawg_mesh_a", &[]),
                section("mesh_d_peer", "amneziawg_mesh_d", &[]),
            ],
            remove: vec![],
        };
        assert_eq!(plan.restarted(), ["mesh_b", "mesh_d"]);
    }
}
