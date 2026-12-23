//! One node's part of a run: its plan reads the router's `network`, `firewall` and `bird.conf`
//! once, its write changes what differs. No state is carried between invocations.

use crate::bird;
use crate::firewall;
use crate::plan;
use crate::uci::{self, Section};
use anyhow::Context;
use sliplib_mesh::render::node_configs;
use sliplib_secrets::mask::Masker;
use sliplib_tool::ssh::Ssh;
use sliplib_tool::{Planned, Run};

/// The router may print back a value it was sent.
fn masked(masker: &Masker, error: anyhow::Error) -> anyhow::Error {
    anyhow::anyhow!(masker.mask(&format!("{error:#}")))
}

pub struct OpenWrt;

/// What a node's write sends, each part only where it changes something, and the secrets its
/// errors are masked of.
pub struct Write {
    bird_conf: Option<String>,
    uci: Option<plan::Write>,
    masker: Masker,
}

impl sliplib_tool::Tool for OpenWrt {
    type Prepared = ();
    type Write = Write;

    fn prepare(&self, _run: &Run<'_>) -> anyhow::Result<()> {
        Ok(())
    }

    fn plan(&self, run: &Run<'_>, _prepared: &(), node: &str) -> anyhow::Result<Planned<Write>> {
        let configs = node_configs(run.mesh, node)?;
        let desired = uci::desired_network(&configs.awg, &configs.router)?;
        let desired_firewall = firewall::desired(&configs.awg, &desired);
        let bird_conf = bird::render(&configs.router, configs.awg.interface_prefix.as_str())?;
        let masker = Masker::new(configs.awg.secrets());
        let router = run.targets.ssh(node);
        let read = || {
            let prefix = uci::prefix(&configs.awg);
            let network = read(&router, uci::CONFIG, |s| uci::owns(&prefix, s), &desired)?;
            let firewall = read(&router, firewall::CONFIG, firewall::owns, &desired_firewall)?;
            firewall::check_zones(&firewall.current)?;
            router
                .run(Some(&plan::as_root(firewall::CHECK_COMMAND)), "")
                .context("failed to check the router's firewall")?;
            let held_bird_conf = router
                .run(Some(&plan::as_root(bird::READ_COMMAND)), "")
                .context("failed to read the router's bird.conf")?;
            anyhow::Ok(([network, firewall], held_bird_conf))
        };
        let (changes, held_bird_conf) = read().map_err(|error| masked(&masker, error))?;
        let bird_lines = bird::diff_lines(&held_bird_conf, &bird_conf);
        let write = Write {
            bird_conf: (!bird_lines.is_empty()).then_some(bird_conf),
            uci: plan::write(&changes),
            masker,
        };
        Ok(Planned {
            converged: plan::converged(&changes, bird_lines, &configs.awg),
            write,
        })
    }

    fn write(&self, run: &Run<'_>, _prepared: &(), node: &str, write: Write) -> anyhow::Result<()> {
        send(&run.targets.ssh(node), &write).map_err(|error| masked(&write.masker, error))
    }
}

/// `bird.conf` goes first, while the network is as it was: a refused one stops the run before any
/// commit, and the reload of the network may cut the link ssh goes over.
fn send(router: &Ssh, write: &Write) -> anyhow::Result<()> {
    if let Some(bird_conf) = &write.bird_conf {
        router
            .run(Some(&plan::as_root(bird::WRITE_COMMAND)), bird_conf)
            .context("failed to change the router's bird.conf")?;
    }
    if let Some(uci) = &write.uci {
        router.run(Some(&plan::as_root(&uci.command)), &uci.batch).context(
            "failed to change the router's network and firewall - if ssh broke off, the commit may have gone through: see with --check",
        )?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use sliplib_secrets::wireguard::fixture_key;

    #[test]
    fn a_secret_the_router_prints_back_is_masked_out_of_the_error() {
        let key = fixture_key("own");
        let error = anyhow::anyhow!("uci: refused private_key='{key}'").context("network");
        let masked = format!("{:#}", masked(&Masker::new([key.as_str()]), error));
        assert!(!masked.contains(&key), "{masked}");
        assert!(masked.contains("network: uci: refused"), "{masked}");
    }
}
