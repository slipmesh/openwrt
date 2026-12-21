//! The router, reached with the system's `ssh`: its configuration picks the user, the port and
//! the key, and an agent or a key file authenticates. A shim but for [`destination`]: running
//! `ssh` is tested only against a router.

use anyhow::{Context, bail};
use std::env::VarError;
use std::io::Write;
use std::process::{Command, Stdio};

const HOST: &str = "SLIPMESH_OPENWRT_HOST";

pub struct Router {
    destination: String,
}

impl Router {
    /// The destination of `ssh`, `[user@]host` or a host of its configuration, from the
    /// environment.
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            destination: destination(|name| std::env::var(name))?,
        })
    }

    /// `command` in the router's shell, `input` on its standard input; its standard output.
    pub fn run(&self, command: &str, input: &str) -> anyhow::Result<String> {
        let mut child = Command::new("ssh")
            .args(["-o", "BatchMode=yes", "--", &self.destination, command])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("failed to start ssh")?;
        child
            .stdin
            .take()
            .context("ssh took no standard input")?
            .write_all(input.as_bytes())
            .context("failed to write to ssh")?;
        let output = child.wait_with_output().context("failed to wait for ssh")?;
        if !output.status.success() {
            bail!(
                "ssh to {} failed ({}): {}",
                self.destination,
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        String::from_utf8(output.stdout).context("the router printed no UTF-8")
    }
}

/// The destination in `HOST`, as `var` gives the environment.
fn destination(var: impl Fn(&str) -> Result<String, VarError>) -> anyhow::Result<String> {
    var(HOST)
        .ok()
        .filter(|d| !d.is_empty())
        .with_context(|| format!("{HOST} is not set - set it to the router's ssh destination"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_destination_is_refused_unset_or_empty_naming_the_variable() {
        for value in [Err(VarError::NotPresent), Ok(String::new())] {
            let error = destination(|_| value.clone()).unwrap_err().to_string();
            assert!(error.contains(HOST), "{error}");
        }
        assert_eq!(
            destination(|_| Ok("root@192.0.2.1".into())).unwrap(),
            "root@192.0.2.1"
        );
    }
}
