//! The one-shot pipeline: read the files of slipmesh.yaml once, read the router's `network`
//! once, change what differs, exit. No state is carried between invocations.

use crate::cli::Cli;
use crate::plan::{self, Plan};
use crate::slipmesh;
use crate::ssh::Router;
use crate::uci;
use anyhow::Context;

pub fn run(cli: &Cli) -> anyhow::Result<Plan> {
    let configs =
        slipmesh::read_node(&cli.inputs, &cli.node).context("failed to read the node's configs")?;
    let desired = uci::desired_network(&configs.awg, &configs.router)?;
    let router = Router::from_env()?;
    let shown = router
        .run(plan::READ_COMMAND, "")
        .context("failed to read the router's network")?;
    let current = plan::parse_show(&shown)?;
    let plan = plan::plan(&uci::prefix(&configs.awg), &current, &desired)?;
    if let Some(write) = plan.write(cli.check) {
        router.run(&write.command, &write.batch).context(
            "failed to change the router's network - if ssh broke off, the commit may have gone through: see with --check",
        )?;
    }
    Ok(plan)
}
