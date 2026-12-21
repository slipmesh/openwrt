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
    let current = plan::parse_show(&router.run("uci -q show network", "")?)?;
    let plan = plan::plan(&uci::prefix(&configs.awg), &current, &desired);
    if cli.applies() && !plan.is_empty() {
        let restart: String = plan
            .restarted()
            .iter()
            .map(|i| format!(" && ifup {i}"))
            .collect();
        router
            .run(
                &format!("uci batch && /etc/init.d/network reload{restart}"),
                &plan.batch()?,
            )
            .context("failed to change the router's network")?;
    }
    Ok(plan)
}
