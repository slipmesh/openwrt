//! One node's run: read the router's `network` once, change what differs. No state is carried
//! between invocations.

use crate::plan;
use crate::uci;
use anyhow::Context;
use sliplib_mesh::render::NodeConfigs;
use sliplib_secrets::mask::Masker;
use sliplib_tool::ssh::Ssh;
use sliplib_tool::{Converged, Counts, Targets};

pub fn converge(targets: &Targets, node: &str, configs: NodeConfigs) -> anyhow::Result<Converged> {
    let desired = uci::desired_network(&configs.awg, &configs.router)?;
    let router = Ssh::new(node, targets.user.as_deref());
    let shown = router
        .run(Some(&plan::as_root(plan::READ_COMMAND)), "")
        .context("failed to read the router's network")?;
    let current = plan::parse_show(&shown)?;
    let plan = plan::plan(&uci::prefix(&configs.awg), &current, &desired)?;
    if let Some(write) = plan::write(&plan, targets.check) {
        router.run(Some(&plan::as_root(&write.command)), &write.batch).context(
            "failed to change the router's network - if ssh broke off, the commit may have gone through: see with --check",
        )?;
    }
    Ok(Converged {
        diff_lines: plan::diff_lines(&plan, &Masker::new(configs.awg.secrets())),
        counts: Counts {
            added: plan.add.len(),
            updated: plan.update.len(),
            removed: plan.remove.len(),
        },
    })
}
