//! What to change in the UCI configs the tool writes: the router's sections, read from `uci show`,
//! against the desired ones, and the commands that make the change. Only sections the tool owns
//! are touched. Pure: no router here.

use crate::firewall;
use crate::uci::{self, Section, Value};
use anyhow::{Context, bail};
use sliplib_config::awg::AwgConfig;
use sliplib_secrets::mask::Masker;
use sliplib_tool::plan::{Held, Plan, diff};
use sliplib_tool::{Converged, Counts};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Reads `config`, refusing one that holds changes nobody committed.
pub fn read_command(config: &str) -> String {
    format!("{}uci -q show {config}", uncommitted(config))
}

/// Stops the command where `config` holds changes nobody committed: the commit would take them
/// along. They are named without their values, which may be keys.
fn uncommitted(config: &str) -> String {
    format!(
        "changes=$(uci changes {config}) || exit 1; \
         if [ -n \"$changes\" ]; then \
         printf '%s\\n' '{config} holds changes nobody committed - commit or revert them first:' \
         \"$(printf '%s\\n' \"$changes\" | cut -d= -f1)\" >&2; \
         exit 1; fi; "
    )
}

/// One config's sections as the router holds them, and what to change of them.
#[derive(Debug)]
pub struct Change {
    pub config: &'static str,
    pub current: Vec<Section>,
    pub plan: Plan<Section>,
}

/// A command for the router's shell and the batch it reads on its standard input.
#[derive(Debug, PartialEq, Eq)]
pub struct Write {
    pub command: String,
    pub batch: String,
}

/// `command` run as root: as is when the ssh user is root, through `sudo -n` otherwise.
pub fn as_root(command: &str) -> String {
    format!(
        "if [ \"$(id -u)\" = 0 ]; then s=; elif command -v sudo >/dev/null; then s='sudo -n'; \
         else echo 'the ssh user is not root and the router has no sudo - install the sudo package, or connect as root' >&2; exit 1; fi; \
         exec $s /bin/sh -c {}",
        quoted(command)
    )
}

/// The diff lines of each change, masked by the node's secrets, then those of a changed file,
/// which holds none, and their counts: a changed file is one update.
pub fn converged(changes: &[Change], files: Vec<String>, awg: &AwgConfig) -> Converged {
    let masker = Masker::new(awg.secrets());
    let mut lines: Vec<String> = changes
        .iter()
        .flat_map(|c| diff_lines(c.config, &c.plan, &masker))
        .collect();
    let changed_files = usize::from(!files.is_empty());
    lines.extend(files);
    let count =
        |of: fn(&Plan<Section>) -> usize| changes.iter().map(|c| of(&c.plan)).sum::<usize>();
    Converged {
        diff_lines: lines,
        counts: Counts {
            added: count(|p| p.add.len()),
            updated: count(|p| p.update.len()) + changed_files,
            removed: count(|p| p.remove.len()),
        },
    }
}

/// `+`, `~` and `-` lines, every secret masked.
fn diff_lines(config: &str, plan: &Plan<Section>, masker: &Masker) -> Vec<String> {
    let shown = |s: &Section| {
        let options: Vec<String> = s
            .options
            .iter()
            .filter_map(|(option, value)| {
                let shown = match value {
                    Value::One(v) => v.clone(),
                    Value::List(v) if v.is_empty() => return None,
                    Value::List(v) => v.join(" "),
                };
                Some(format!("{option}={shown}"))
            })
            .collect();
        format!("{config}.{} ({}): {}", s.name, s.kind, options.join(", "))
    };
    let added = plan.add.iter().map(|s| format!("+ {}", shown(s)));
    let updated = plan.update.iter().map(|(_, s)| format!("~ {}", shown(s)));
    let removed = plan.remove.iter().map(|name| format!("- {config}.{name}"));
    added
        .chain(updated)
        .chain(removed)
        .map(|line| masker.mask(&line))
        .collect()
}

/// What changes the router, unless nothing differs.
///
/// Changes staged since the read, while earlier routers were written, stop it as they stop the
/// read.
///
/// `uci batch` exits with 0 when a command in it fails, so any output is taken for a failure
/// and its changes reverted before the commit. The reload and `ifup` run detached from the
/// session: an `ifup` of the link the session itself goes through takes the link down. Started
/// with `-x` alone, `start-stop-daemon` would take any `/bin/sh`, such as a reload still running
/// from an earlier write, for this one and start nothing; the empty `-p` matches no process.
///
/// fw4's reload exits with 0 when nft refuses the ruleset, so `fw4 check` renders and checks the
/// staged firewall before the commit. The firewall reloads first and in the session: nft matches
/// the zone's devices by name, up yet or not. Every step after the commit runs whatever an earlier
/// one gave, so a committed network is always reloaded, and any failure fails the command.
pub fn write(changes: &[Change]) -> Option<Write> {
    let changed: Vec<&Change> = changes.iter().filter(|c| !c.plan.is_empty()).collect();
    if changed.is_empty() {
        return None;
    }
    let configs = || changed.iter().map(|c| c.config);
    let refusals: String = configs().map(uncommitted).collect();
    let revert: String = configs().map(|c| format!("uci revert {c}; ")).collect();
    let mut steps: Vec<String> = configs().map(|c| format!("uci commit {c}")).collect();
    let firewall_changed = configs().any(|c| c == firewall::CONFIG);
    let check = if firewall_changed {
        " && errors=$(fw4 check 2>&1)"
    } else {
        ""
    };
    if firewall_changed {
        steps.push("/etc/init.d/firewall reload".to_owned());
    }
    if let Some(network) = changed.iter().find(|c| c.config == uci::CONFIG) {
        let ifup: String = restarted(&network.plan, &network.current)
            .iter()
            .map(|i| format!("; ifup {i}"))
            .collect();
        steps.push(format!(
            "start-stop-daemon -S -b -p /dev/null -x /bin/sh -- -c '/etc/init.d/network reload{ifup}'"
        ));
    }
    Some(Write {
        command: format!(
            "{refusals}errors=$(uci batch 2>&1) && [ -z \"$errors\" ]{check} || \
             {{ {revert}printf '%s\\n' \"$errors\" >&2; exit 1; }}; failed=0; {}exit $failed",
            steps
                .iter()
                .map(|step| format!("{step} || failed=1; "))
                .collect::<String>()
        ),
        batch: changed.iter().map(|c| batch(c.config, &c.plan)).collect(),
    })
}

/// A changed section is written anew. uci numbers `@<kind>[n]` over the sections of a kind as they
/// stand, so a delete renumbers those after it: anonymous sections go first, from the highest
/// index.
fn batch(config: &str, plan: &Plan<Section>) -> String {
    let updated = || plan.update.iter().map(|(_, s)| s);
    let mut removed: Vec<&String> = plan.remove.iter().collect();
    removed.sort_by_key(|name| Reverse(anonymous_index(name)));
    let mut batch = String::new();
    for name in removed.into_iter().chain(updated().map(|s| &s.name)) {
        batch.push_str(&format!("delete {config}.{name}\n"));
    }
    for section in plan.add.iter().chain(updated()) {
        batch.push_str(&format!("set {config}.{}={}\n", section.name, section.kind));
        for (option, value) in &section.options {
            let (verb, values) = match value {
                Value::One(v) => ("set", std::slice::from_ref(v)),
                Value::List(v) => ("add_list", v.as_slice()),
            };
            for value in values {
                batch.push_str(&format!(
                    "{verb} {config}.{}.{option}={}\n",
                    section.name,
                    quoted(value)
                ));
            }
        }
    }
    batch
}

/// `value` in single quotes for the shell and `uci`, a quote inside written `'\''`.
fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

/// `n` of an anonymous section `@<kind>[n]`.
fn anonymous_index(name: &str) -> Option<usize> {
    let (_, index) = name
        .strip_prefix('@')?
        .strip_suffix(']')?
        .rsplit_once('[')?;
    index.parse().ok()
}

/// The interfaces neither written nor removed whose peer is: `network reload` applies a change of
/// an interface section and no other.
fn restarted(plan: &Plan<Section>, current: &[Section]) -> Vec<String> {
    let written = || plan.add.iter().chain(plan.update.iter().map(|(_, s)| s));
    let removed = current.iter().filter(|s| plan.remove.contains(&s.name));
    let mut names: Vec<String> = written()
        .chain(removed)
        .filter_map(|s| s.kind.strip_prefix("amneziawg_"))
        .filter(|name| {
            !written().any(|s| s.name == *name) && !plan.remove.iter().any(|r| r == name)
        })
        .map(str::to_owned)
        .collect();
    names.sort_unstable();
    names.dedup();
    names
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

/// A wanted name that a section the tool does not own holds stops the plan: the tool would take
/// that section over.
pub fn plan(
    config: &str,
    owns: impl Fn(&Section) -> bool,
    current: &[Section],
    desired: &[Section],
) -> anyhow::Result<Plan<Section>> {
    if let Some(have) = desired.iter().find_map(|want| {
        current
            .iter()
            .find(|have| have.name == want.name && !owns(have))
    }) {
        bail!(
            "{config}.{} is there already, a {} this tool does not own - rename it, or the node it would take the name of",
            have.name,
            have.kind
        );
    }
    let held: Vec<Held<Section>> = current
        .iter()
        .filter(|have| owns(have))
        .map(|have| Held {
            id: have.name.clone(),
            value: have.clone(),
        })
        .collect();
    Ok(diff(
        &held,
        desired,
        |section| section.name.clone(),
        |have, want| comparable(have) == comparable(want),
    ))
}

/// The output of `uci -q show <config>`: `<config>.<name>=<kind>` opens a section, and each of
/// `<config>.<name>.<option>='<value>' ['<value>'...]` gives one of its options. A section of no
/// name shows as `@<kind>[<n>]`. A value holding a new line goes on over the lines that follow.
pub fn parse_show(config: &str, output: &str) -> anyhow::Result<Vec<Section>> {
    let mut records: Vec<String> = Vec::new();
    for line in output.lines() {
        match records.last_mut() {
            Some(last) if !(line.starts_with(&format!("{config}.")) && line.contains('=')) => {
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
        // Without the value, which may be a key.
        let refused = |why: &str| format!("`uci show` printed `{path}` {why}");
        let path = path
            .strip_prefix(&format!("{config}."))
            .with_context(|| refused(&format!("outside {config}")))?;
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
                    .with_context(|| refused("before its section"))?;
                let values =
                    unquote(value).with_context(|| refused("with a badly quoted value"))?;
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
    use crate::test_support::network;
    use crate::uci::desired_network;
    use sliplib_secrets::wireguard::fixture_key;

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

    fn plan_network(current: &[Section], desired: &[Section]) -> anyhow::Result<Plan<Section>> {
        plan("network", |s| uci::owns("mesh_", s), current, desired)
    }

    fn change(config: &'static str, plan: Plan<Section>) -> Change {
        Change {
            config,
            current: Vec::new(),
            plan,
        }
    }

    fn plan_of(add: Vec<Section>, update: Vec<Section>, remove: &[&str]) -> Plan<Section> {
        Plan {
            add,
            update: update.into_iter().map(|s| (s.name.clone(), s)).collect(),
            remove: remove.iter().map(|&name| name.to_owned()).collect(),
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
        let sections = parse_show("network", output).unwrap();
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
    fn a_line_uci_never_prints_is_refused_naming_it_without_its_value() {
        for (output, named) in [
            (
                "network.a=interface\nnetwork.a.private_key='k3y\n",
                "network.a.private_key",
            ),
            ("network.a.private_key='k3y'\n", "network.a.private_key"),
            ("firewall.a.private_key='k3y'\n", "firewall.a.private_key"),
        ] {
            let error = parse_show("network", output).unwrap_err().to_string();
            assert!(error.contains(named), "{error}");
            assert!(!error.contains("k3y"), "{error}");
        }
    }

    #[test]
    fn an_unchanged_section_is_left_and_a_one_value_list_matches_its_option() {
        let current = parse_show("network", 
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
        assert!(plan_network(&current, &desired).unwrap().is_empty());
    }

    #[test]
    fn a_new_section_is_added_a_changed_one_updated_and_a_stale_owned_one_removed() {
        let current = parse_show(
            "network",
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
        let plan = plan_network(&current, &desired).unwrap();
        assert_eq!(
            plan,
            plan_of(
                vec![desired[1].clone()],
                vec![desired[0].clone()],
                &["mesh_old"]
            )
        );
    }

    #[test]
    fn a_wanted_section_whose_name_another_one_holds_is_refused_naming_it() {
        let current = parse_show(
            "network",
            "network.mesh_vpn=interface\nnetwork.mesh_vpn.proto='wireguard'\n",
        )
        .unwrap();
        let desired = [section(
            "mesh_vpn",
            "interface",
            &[("proto", &["amneziawg"])],
        )];
        let error = plan_network(&current, &desired).unwrap_err().to_string();
        assert!(error.contains("network.mesh_vpn"), "{error}");
    }

    #[test]
    fn a_value_holding_a_new_line_goes_on_over_the_lines_that_follow() {
        let sections = parse_show("network", 
            "network.lan=interface\nnetwork.lan.description='one\ntwo=2'\nnetwork.lan.proto='static'\n",
        )
        .unwrap();
        assert_eq!(sections[0].value("description"), Some("one\ntwo=2"));
        assert_eq!(sections[0].value("proto"), Some("static"));
    }

    #[test]
    fn the_batch_writes_a_changed_section_anew_and_a_quote_as_uci_reads_it() {
        let plan = plan_of(
            vec![section("mesh_b", "interface", &[("i1", &["a'b"])])],
            vec![section(
                "mesh_a",
                "interface",
                &[("addresses", &["fe80::2/64", "198.51.100.9/32"])],
            )],
            &["mesh_old"],
        );
        assert_eq!(
            batch("network", &plan),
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
    fn a_write_commits_only_a_clean_batch_and_reloads_detached() {
        let plan = plan_of(
            vec![],
            vec![section("mesh_a_peer", "amneziawg_mesh_a", &[])],
            &[],
        );
        let changes = [change("network", plan.clone())];
        let unchanged = [change("network", plan_of(vec![], vec![], &[]))];
        assert_eq!(write(&unchanged), None);
        let write = write(&changes).unwrap();
        assert_eq!(write.batch, batch("network", &plan));
        assert_eq!(
            write.command,
            uncommitted("network")
                + "errors=$(uci batch 2>&1) && [ -z \"$errors\" ] || \
             { uci revert network; printf '%s\\n' \"$errors\" >&2; exit 1; }; failed=0; \
             uci commit network || failed=1; \
             start-stop-daemon -S -b -p /dev/null -x /bin/sh -- -c '/etc/init.d/network reload; ifup mesh_a' || failed=1; \
             exit $failed"
        );
    }

    #[test]
    fn the_firewall_and_the_network_go_in_one_batch_a_refused_firewall_reverts_both_and_it_reloads_first()
     {
        let zone = section("slipmesh", "zone", &[("name", &["mesh"])]);
        let firewall = plan_of(vec![zone], vec![], &[]);
        let network = plan_of(
            vec![],
            vec![section("mesh_a_peer", "amneziawg_mesh_a", &[])],
            &[],
        );
        let changes = [
            change("network", network.clone()),
            change("firewall", firewall.clone()),
        ];
        let write = write(&changes).unwrap();
        assert_eq!(
            write.batch,
            batch("network", &network) + &batch("firewall", &firewall)
        );
        assert_eq!(
            write.command,
            uncommitted("network")
                + &uncommitted("firewall")
                + "errors=$(uci batch 2>&1) && [ -z \"$errors\" ] && errors=$(fw4 check 2>&1) || \
             { uci revert network; uci revert firewall; printf '%s\\n' \"$errors\" >&2; exit 1; }; \
             failed=0; uci commit network || failed=1; uci commit firewall || failed=1; \
             /etc/init.d/firewall reload || failed=1; \
             start-stop-daemon -S -b -p /dev/null -x /bin/sh -- -c '/etc/init.d/network reload; ifup mesh_a' || failed=1; \
             exit $failed"
        );

        let only_firewall = write_of(&[
            change("firewall", firewall),
            change("network", plan_of(vec![], vec![], &[])),
        ]);
        assert_eq!(
            only_firewall,
            uncommitted("firewall")
                + "errors=$(uci batch 2>&1) && [ -z \"$errors\" ] && errors=$(fw4 check 2>&1) || \
             { uci revert firewall; printf '%s\\n' \"$errors\" >&2; exit 1; }; \
             failed=0; uci commit firewall || failed=1; /etc/init.d/firewall reload || failed=1; exit $failed"
        );
    }

    fn write_of(changes: &[Change]) -> String {
        write(changes).unwrap().command
    }

    #[test]
    fn a_command_runs_as_is_for_root_and_through_sudo_for_another_user() {
        assert_eq!(
            as_root("printf '%s' x"),
            "if [ \"$(id -u)\" = 0 ]; then s=; elif command -v sudo >/dev/null; then s='sudo -n'; \
             else echo 'the ssh user is not root and the router has no sudo - install the sudo package, or connect as root' >&2; exit 1; fi; \
             exec $s /bin/sh -c 'printf '\\''%s'\\'' x'"
        );
    }

    #[test]
    fn the_diff_masks_every_secret_and_leaves_out_empty_lists() {
        let plan = plan_of(
            vec![section(
                "mesh_b",
                "interface",
                &[
                    ("private_key", &["secret"]),
                    ("addresses", &[]),
                    ("mtu", &["1400"]),
                ],
            )],
            vec![section(
                "mesh_a_peer",
                "amneziawg_mesh_a",
                &[
                    ("public_key", &["pub"]),
                    ("allowed_ips", &["0.0.0.0/0", "::/0"]),
                ],
            )],
            &["mesh_old"],
        );
        assert_eq!(
            diff_lines("network", &plan, &Masker::new(["secret"])),
            [
                "+ network.mesh_b (interface): private_key=<redacted>, mtu=1400",
                "~ network.mesh_a_peer (amneziawg_mesh_a): public_key=pub, allowed_ips=0.0.0.0/0 ::/0",
                "- network.mesh_old",
            ]
        );
    }

    #[test]
    fn an_interface_whose_peer_alone_changes_is_restarted() {
        let plan = plan_of(
            vec![
                section("mesh_c", "interface", &[]),
                section("mesh_c_peer", "amneziawg_mesh_c", &[]),
                section("mesh_b_peer", "amneziawg_mesh_b", &[]),
            ],
            vec![
                section("mesh_a", "interface", &[]),
                section("mesh_a_peer", "amneziawg_mesh_a", &[]),
                section("mesh_d_peer", "amneziawg_mesh_d", &[]),
            ],
            &[],
        );
        assert_eq!(restarted(&plan, &[]), ["mesh_b", "mesh_d"]);
    }

    #[test]
    fn an_interface_whose_peer_alone_is_removed_is_restarted_and_a_removed_one_is_not() {
        let current = [
            section("mesh_a", "interface", &[("proto", &["amneziawg"])]),
            section("@amneziawg_mesh_a[0]", "amneziawg_mesh_a", &[]),
            section("mesh_e", "interface", &[("proto", &["amneziawg"])]),
            section("mesh_e_peer", "amneziawg_mesh_e", &[]),
        ];
        let plan = plan_of(
            vec![],
            vec![],
            &["@amneziawg_mesh_a[0]", "mesh_e", "mesh_e_peer"],
        );
        assert_eq!(restarted(&plan, &current), ["mesh_a"]);
    }

    #[test]
    fn anonymous_sections_are_deleted_from_the_highest_index_before_any_named_one() {
        let plan = plan_of(
            vec![],
            vec![],
            &["mesh_old", "@amneziawg_mesh_a[0]", "@amneziawg_mesh_a[1]"],
        );
        assert_eq!(
            batch("network", &plan),
            "delete network.@amneziawg_mesh_a[1]\n\
             delete network.@amneziawg_mesh_a[0]\n\
             delete network.mesh_old\n"
        );
    }

    #[test]
    fn changes_nobody_committed_stop_the_read_naming_each_without_its_value() {
        let output = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(format!(
                "uci() {{ [ \"$1\" = changes ] && printf '%s\\n' \"network.mesh_a.private_key='secret'\" '-network.old'; }}; {}",
                read_command("network")
            ))
            .output()
            .unwrap();
        assert!(!output.status.success());
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(errors.contains("network.mesh_a.private_key"), "{errors}");
        assert!(errors.contains("-network.old"), "{errors}");
        assert!(!errors.contains("secret"), "{errors}");
    }

    #[test]
    fn changes_staged_since_the_read_stop_the_write_before_its_batch() {
        let plan = plan_of(
            vec![],
            vec![section("mesh_a_peer", "amneziawg_mesh_a", &[])],
            &[],
        );
        let output = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(format!(
                "uci() {{ if [ \"$1\" = changes ]; then printf '%s\\n' \"network.mesh_a.private_key='secret'\"; else echo \"uci $1 ran\" >&2; fi; }}; {}",
                write_of(&[change("network", plan)])
            ))
            .output()
            .unwrap();
        assert!(!output.status.success());
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(
            errors.contains("network holds changes nobody committed"),
            "{errors}"
        );
        assert!(errors.contains("network.mesh_a.private_key"), "{errors}");
        assert!(!errors.contains("secret"), "{errors}");
        assert!(!errors.contains("ran"), "{errors}");
    }

    #[test]
    fn a_plan_and_a_changed_file_are_shown_with_the_nodes_secrets_masked_and_counted() {
        let (awg, router) = network("wireguard: {port: 51820}");
        let desired = desired_network(&awg, &router).unwrap();
        let plan = plan_network(&[], &desired).unwrap();
        let files = vec!["~ /etc/bird.conf".to_owned(), "+changed".to_owned()];
        let zone = section("slipmesh", "zone", &[("name", &["mesh"])]);
        let changes = [
            change("network", plan),
            change("firewall", plan_of(vec![zone], vec![], &[])),
        ];
        let shown_with = converged(&changes, files, &awg);
        let unchanged = converged(&changes, Vec::new(), &awg);
        let converged = shown_with;
        let shown = converged.diff_lines.join("\n");
        assert!(shown.ends_with("~ /etc/bird.conf\n+changed"), "{shown}");
        assert!(
            shown.contains("+ firewall.slipmesh (zone): name=mesh"),
            "{shown}"
        );
        assert!(!shown.contains(&fixture_key("node-b")), "{shown}");
        assert!(shown.contains("private_key=<redacted>"), "{shown}");
        assert_eq!(
            (
                converged.counts.added,
                converged.counts.updated,
                converged.counts.removed
            ),
            (desired.len() + 1, 1, 0)
        );
        assert_eq!(unchanged.counts.updated, 0);
    }
}
