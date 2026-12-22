# Code style

The Rust crate of `slipmesh-openwrt`. The packages under `package/` follow OpenWrt's own
conventions.

## Formatting and lints

- `cargo fmt` with [`rustfmt.toml`](../rustfmt.toml): edition 2024, Unix newlines, field-init and
  `?` shorthand.
- `cargo clippy --all-targets --all-features -- -D warnings` with [`clippy.toml`](../clippy.toml);
  the shared CI workflow runs it with `-D warnings`, so a warning fails CI.
- `cargo deny --locked check licenses bans sources` against [`deny.toml`](../deny.toml).
- Markdown follows [`.markdownlint-cli2.jsonc`](../.markdownlint-cli2.jsonc).

## Layout

- One binary crate. Every module but `main.rs` opens with a `//!` comment saying its role.
- The logic that decides anything is in modules that take and return plain values: `uci` (what
  the router's `network` should hold), `firewall` (its `firewall`), `bird` (its `/etc/bird.conf`)
  and `plan` (what of those configs to change, and the commands that do).
- The command line, reading the files, `ssh` and the add/update/remove diff are `sliplib-tool`'s;
  `run` is the platform's `Tool`: its `plan` reads and computes, its `write` sends.
- The mesh's config types come from `sliplib`, by release tag; there is no local copy of their
  schema.

## Behaviour every change keeps

- The router is reached as `ssh <node>`; keys go on `ssh`'s standard input, never on a command
  line.
- The tool touches only the sections it owns, those of `network` named with the links' prefix and
  `router_lo`, those of `firewall` named `slipmesh` and `slipmesh_*`, and `/etc/bird.conf`.
- A `--check` run does every read and every diff; only the writes are gated on it.
- A key never reaches the log or the diff.

## Naming

- Types and functions say what they are for, not how.
- A test is named for the behaviour it pins, as a sentence.

## Error handling

- `anyhow::Result` throughout: this is a binary, and the error ends as one logged chain.
- The files are read and the desired state computed before the router is reached. Every router is
  planned before any is written, and an error in a plan stops the run before any write on any
  router.
- A new error names what it is about - the file, the variable, the node, the section and option.
- `unwrap`/`expect` only in tests.

## Tests

- Tests sit in `#[cfg(test)] mod tests` at the end of the file they test; `tests/cli.rs` runs the
  binary as a caller does and pins the log lines it sees, wording included.
- A test pins behaviour of this repository's code, not another crate's or anything that holds by
  construction. A unit test pins what an error names, not its wording.
- Networks in fixtures come from `sliplib_tool::test_support::TwoNodes` and keys from
  `sliplib_secrets::wireguard::fixture_key`, addresses and names from the documentation ranges;
  nothing is taken from a live config.
- Before a pull request, run `cargo mutants` on the changed code; what it may skip is listed with
  the reason in [`.cargo/mutants.toml`](../.cargo/mutants.toml).

## Comments

A comment says only why the code has to be that way - an external constraint or a non-obvious
consequence, including how OpenWrt behaves - and tells no history of how the code got here; the
code says what it does.
