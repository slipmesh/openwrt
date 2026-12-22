//! One node's run: read the router's `network`, `firewall` and `bird.conf` once, change what differs. No state
//! is carried between invocations.

use crate::bird;
use crate::firewall;
use crate::plan;
use crate::uci::{self, Section};
use anyhow::Context;
use sliplib_mesh::render::NodeConfigs;
use sliplib_tool::ssh::Ssh;
use sliplib_tool::{Converged, Targets};

pub fn converge(targets: &Targets, node: &str, configs: NodeConfigs) -> anyhow::Result<Converged> {
    let desired = uci::desired_network(&configs.awg, &configs.router)?;
    let desired_firewall = firewall::desired(&configs.awg, &desired);
    let bird_conf = bird::render(&configs.router, configs.awg.interface_prefix.as_str())?;
    let router = targets.ssh(node);
    let prefix = uci::prefix(&configs.awg);
    let network = read(&router, uci::CONFIG, |s| uci::owns(&prefix, s), &desired)?;
    let firewall = read(&router, firewall::CONFIG, firewall::owns, &desired_firewall)?;
    firewall::check_zones(&firewall.current)?;
    router
        .run(Some(&plan::as_root(firewall::CHECK_COMMAND)), "")
        .context("failed to check the router's firewall")?;
    let changes = [network, firewall];
    let held_bird_conf = router
        .run(Some(&plan::as_root(bird::READ_COMMAND)), "")
        .context("failed to read the router's bird.conf")?;
    let bird_lines = bird::diff_lines(&held_bird_conf, &bird_conf);
    // First, while the network is as it was: a refused bird.conf stops the run before any commit,
    // and the reload of the network may cut the link ssh goes over.
    if !targets.check && !bird_lines.is_empty() {
        router
            .run(Some(&plan::as_root(bird::WRITE_COMMAND)), &bird_conf)
            .context("failed to change the router's bird.conf")?;
    }
    if let Some(write) = plan::write(&changes, targets.check) {
        router.run(Some(&plan::as_root(&write.command)), &write.batch).context(
            "failed to change the router's network and firewall - if ssh broke off, the commit may have gone through: see with --check",
        )?;
    }
    Ok(plan::converged(&changes, bird_lines, &configs.awg))
}

fn read(
    router: &Ssh,
    config: &'static str,
    owns: impl Fn(&Section) -> bool,
    desired: &[Section],
) -> anyhow::Result<plan::Change> {
    let shown = router
        .run(Some(&plan::as_root(&plan::read_command(config))), "")
        .with_context(|| format!("failed to read the router's {config}"))?;
    let current = plan::parse_show(config, &shown)?;
    let plan = plan::plan(config, owns, &current, desired)?;
    Ok(plan::Change {
        config,
        current,
        plan,
    })
}
