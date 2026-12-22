//! One node's run: read the router's `network` and `bird.conf` once, change what differs. No state
//! is carried between invocations.

use crate::bird;
use crate::plan;
use crate::uci;
use anyhow::Context;
use sliplib_mesh::render::NodeConfigs;
use sliplib_tool::ssh::Ssh;
use sliplib_tool::{Converged, Targets};

pub fn converge(targets: &Targets, node: &str, configs: NodeConfigs) -> anyhow::Result<Converged> {
    let desired = uci::desired_network(&configs.awg, &configs.router)?;
    let bird_conf = bird::render(&configs.router, configs.awg.interface_prefix.as_str())?;
    let router = Ssh::new(node, targets.user.as_deref());
    let shown = router
        .run(Some(&plan::as_root(plan::READ_COMMAND)), "")
        .context("failed to read the router's network")?;
    let current = plan::parse_show(&shown)?;
    let plan = plan::plan(&uci::prefix(&configs.awg), &current, &desired)?;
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
    if let Some(write) = plan::write(&plan, &current, targets.check) {
        router.run(Some(&plan::as_root(&write.command)), &write.batch).context(
            "failed to change the router's network - if ssh broke off, the commit may have gone through: see with --check",
        )?;
    }
    Ok(plan::converged(&plan, bird_lines, &configs.awg))
}
