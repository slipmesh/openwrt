# Releasing

`slipmesh-openwrt` is released as plain semver, cut from `main`. The router's packages are not part
of it: every push to `main` publishes them, each under the version of its own `Makefile`, in releases
tagged `<OpenWrt release>/<target>/<subtarget>`, which are never the latest one.

## Cutting a release

1. Run Actions, then Release PR, on `main`, with the version or empty. Empty computes it from the
   conventional commits since the last tag: before 1.0 a breaking change (`feat!`, a
   `BREAKING CHANGE:` footer) or a `feat` raises the minor version, anything else the patch. The
   first release, `v0.1.0`, is given by hand: with no tag before it there is nothing to compute from.
2. The pull request it opens moves `Cargo.toml`'s `version` to the same number without the `v` and
   regenerates `CHANGELOG.md`. Merge it.
3. Only that push builds `slipmesh-openwrt-linux-{amd64,arm64}`, once fmt, clippy, the tests and
   `cargo audit` pass. Once the build succeeds, the commit is tagged and the GitHub Release gets the
   binaries with a `SHA256SUMS`. A failed build leaves no tag, so the same version can be released
   again after the fix. If a later step fails, Re-run failed jobs finishes the release while the
   run's artifacts last, 14 days.

## Withdrawing a broken release

A published release stays: a deleted tag would be reused by the next run of the same version. Put
a warning at the top of its GitHub Release notes naming the release that replaces it, and fix
forward with the next version.
