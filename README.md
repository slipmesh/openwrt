# openwrt

OpenWrt packages for a router that is a node of a [slipmesh](https://github.com/slipmesh) network,
and `slipmesh-openwrt`, which configures such a router from `slipmesh.yaml`.

| package | what it is |
| --- | --- |
| `kmod-amneziawg` | the AmneziaWG kernel module, with fixes from Linux's WireGuard |
| `amneziawg-tools` | `awg`, the netifd protocol `amneziawg` and `amneziawg_watchdog` |
| `luci-proto-amneziawg` | the protocol `amneziawg` in LuCI and a page of its status |

## Install

`slipmesh-openwrt` is a binary from a release, amd64 or arm64:

```sh
gh release download <tag> --repo slipmesh/openwrt --pattern slipmesh-openwrt-linux-amd64 --pattern SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
install -D -m 0755 slipmesh-openwrt-linux-amd64 "$HOME/.local/bin/slipmesh-openwrt"
```

On arm64, `arm64` takes the place of `amd64`; the tags `v*` are listed on the
[Releases](https://github.com/slipmesh/openwrt/releases) page. Or build it for the host:

```sh
cargo install --locked --git https://github.com/slipmesh/openwrt --tag <tag> slipmesh-openwrt
```

The router's packages come from the `apk` repository that [CI](.github/workflows/ci.yml)
publishes from `main`, signed: a GitHub Release per OpenWrt release and target, tagged
`<release>/<target>/<subtarget>`. Those of earlier OpenWrt releases stay. A package fits one OpenWrt
release and one target: `apk` refuses it on another kernel.
[The install page](https://slipmesh.github.io/openwrt/), [`pages/index.html`](pages/index.html), lists
what is there. On the router:

```sh
. /etc/openwrt_release
wget -O /etc/apk/keys/slipmesh-openwrt.pem https://raw.githubusercontent.com/slipmesh/openwrt/main/keys/slipmesh-openwrt.pem
echo "https://github.com/slipmesh/openwrt/releases/download/$DISTRIB_RELEASE/$DISTRIB_TARGET/packages.adb" \
  > /etc/apk/repositories.d/slipmesh.list
apk update && apk add amneziawg-tools && service network restart
```

For LuCI, `luci-proto-amneziawg` takes the place of `amneziawg-tools` and brings it along.

The key is [`keys/slipmesh-openwrt.pem`](keys/slipmesh-openwrt.pem) of this repository. An upgrade of
OpenWrt keeps neither file nor the packages: run these lines again after it.

## Building

Needs x86_64 Linux, the only one OpenWrt publishes its SDK for, with `curl`, `zstd` and the
[packages OpenWrt's build system asks for](https://openwrt.org/docs/guide-developer/toolchain/install-buildsystem).

```sh
make help                          # the targets there are
make packages TARGET=armsr/armv8   # mediatek/filogic when left out
```

The last lines printed are the paths of the packages. After them, `make repo` signs an index of them into
`build/repo/<release>/<target>/<subtarget>/` with `KEY=`, the private key, and checks the index with
`PUBKEY=`, the public one.

## Configuring

`amneziawg-tools` is OpenWrt's `wireguard-tools` for AmneziaWG: an interface takes the options of
[`proto wireguard`](https://openwrt.org/docs/guide-user/network/tunneling_interface_protocols) with
`proto amneziawg`, and its peers are sections `amneziawg_<interface>`. The parameters of AmneziaWG
are options of the interface, under the names that `AWG_OPTIONS` in
[`amneziawg.sh`](package/amneziawg-tools/files/amneziawg.sh) maps to the keys of `awg`:

```text
config interface 'awg_east'
    option proto 'amneziawg'
    option private_key '<private key>'
    option listen_port '51820'
    list addresses '192.0.2.1/31'
    option jc '4'
    option jmin '10'
    option jmax '50'
    option h1 '100000-100100'

config amneziawg_awg_east
    option public_key '<public key of east>'
    option endpoint_host '203.0.113.2'
    option endpoint_port '51820'
    list allowed_ips '0.0.0.0/0'
```

The device takes the name of the interface: letters, digits and `_`, at most 15 of them.
`service network reload` sees a change of the interface section alone: after changing a peer, run
`ifup <interface>`.

## slipmesh-openwrt

A one-shot tool for the workstation: it computes the router's node in the files of `slipmesh.yaml`
with [`sliplib-mesh`](https://github.com/slipmesh/sliplib), reads the router's `network` and `firewall`
configs and `/etc/bird.conf` over SSH, writes what differs, `bird.conf` first, then `network` and
`firewall` in one `uci batch`, and exits. [Install](#install) says how to get it.

```sh
slipmesh-openwrt apply --in mesh.yaml secrets.yaml [--node node-b]... [--user root] [--check] [--diff]
```

- `--in` - the files of `slipmesh.yaml` as plain text, one or several, laid over each other as
  sliplib's
  [several files](https://github.com/slipmesh/sliplib/blob/main/docs/slipmesh-yaml.md#several-files)
  says. They hold every node's private key: decrypt them for the run and remove the plaintext after.
- `--node` - a router's node in the files, a node of `platform: openwrt`; may be repeated. Without
  it the run takes every node of `openwrt`. It reads and plans every router first, and a failure
  there writes nothing; then it writes them one after another and stops at the first that fails.
- `--user` - the user `ssh` logs in as, over the `User` of `~/.ssh/config`.
- `--check` - compute the diff but don't apply it.
- `--diff` - print to stdout the sections it adds, changes and removes and the lines of
  `/etc/bird.conf` that change, under the node's name, private keys and the header protection key
  hidden; the other parameters of AmneziaWG, `i1` among them, are printed as they are. Each
  router's diff is printed as it is planned, before any is written; a `converge complete` line of
  the log, on stderr, marks each router written.

A router is reached as `ssh <node>`: `~/.ssh/config` gives a `Host` of the node's name its host
name, port, key and user. `ssh` runs with `BatchMode`: the key has to work without a prompt. A
user other than root runs the commands through `sudo -n`, so the router needs the `sudo` package
and a rule that lets that user run `/bin/sh` without a password.

The router needs `kmod-amneziawg` and `amneziawg-tools` (see [Install](#install)), and
`bird3` and `bird3c` from OpenWrt's own feed, installed and running before the first run: without
`/etc/bird.conf` even `--check` stops. The tool owns `/etc/bird.conf` whole: it renders it
from [`templates/bird.conf.j2`](templates/bird.conf.j2), puts it in place only once `bird -p`
takes it, and loads it with `birdc configure`; a file BIRD does not load, or a BIRD that is not
running, puts the old one back and stops the run. OSPF runs on the links' interfaces and on `lo`, which BIRD takes
without `127.0.0.0/8`, `::1` and link-local addresses. It owns these sections of `network`, and
adds, rewrites or removes them; a section of another kind under one of their names stops the run:

- per link of the node, the interface `<prefix><peer>` of `proto amneziawg` and its peer section
  `<prefix><peer>_peer` of type `amneziawg_<prefix><peer>`, where `<prefix>` is
  `mesh.interface_prefix` and every `-` of both becomes `_`: a link of type `wireguard` is an
  AmneziaWG interface without obfuscation;
- `router_lo`, the node's loopback addresses on `lo`. On a device without carrier, such as a bridge
  without ports, IPv6 addresses stay tentative and OSPF leaves it out, and the netifd of OpenWrt
  25.12 creates no dummy device.

And these of `firewall`:

- `slipmesh`, the zone `mesh` of the links' devices, each by name, accepting input, output and
  forwarding within it, with the MSS of TCP connections clamped to the route's MTU;
- `slipmesh_from_lan` and `slipmesh_to_lan`, forwarding from the zone `lan` to `mesh` and back;
- `slipmesh_links`, a rule accepting UDP from the zone `wan` on the ports of the node's links.

A section of another kind under one of these names stops the run, and so does a router without a
zone `wan` or `lan`: fw4 would skip the sections naming it. So does a firewall that `fw4 check`
refuses as it stands, before anything is written.

It stops while `network` or `firewall` holds changes nobody committed (`uci changes <config>`),
since its commit would take them along, and names them without their values: when it reads them,
and again right before it writes them. A firewall that
`fw4 check` refuses is reverted with the rest of the batch before the commit. After the commit it
reloads the firewall, then starts `service network reload` whatever the firewall's reload gave, and
`ifup` for an interface whose peer alone changed or went, detached from the SSH session, which a
link it restarts may carry. If the session breaks off, the commit may have gone through: rerun with
`--check`.

## Signing

The private key is the repository secret `APK_SIGNING_KEY`, the public one is in `keys/`. Pull
requests sign with a throwaway key. A pair is made with:

```sh
openssl ecparam -name prime256v1 -genkey -noout -out private-key.pem
openssl ec -in private-key.pem -pubout -out keys/slipmesh-openwrt.pem
```

A new key replaces both and the file in `/etc/apk/keys` of every router. The repository's
administrator turns GitHub Pages on once, with "GitHub Actions" as its source.

## Pins

- [`Makefile`](Makefile): the OpenWrt release, `OPENWRT_VERSION`.
- [`package/kmod-amneziawg`](package/kmod-amneziawg): the module's version and checksum, `AWG_REF` and
  `PKG_HASH` in its `Makefile`, and its patches. They are those of
  [talos-kernel](https://github.com/slipmesh/talos-kernel): change both together, so that a router
  runs the module the Talos nodes run. Its patch 0004 is left out: it needs Linux 6.16, and OpenWrt
  25.12 has 6.12. Raise `PKG_RELEASE` with a change of the patches alone: `apk upgrade` goes by the
  version.
- [`package/amneziawg-tools`](package/amneziawg-tools): the version of `awg` and its checksum,
  `PKG_VERSION` and `PKG_HASH`. Raise `PKG_RELEASE` with any change that keeps `PKG_VERSION`.
- [`package/luci-proto-amneziawg`](package/luci-proto-amneziawg): LuCI's `luci-proto-wireguard` at the
  revision of LuCI that `PKG_VERSION` names: that of the OpenWrt release's `feeds.conf.default`, as
  `luci.mk` names it, `YY.DDD.SSSSS` from its commit time in UTC, without the `~hash`: GitHub renames
  a release's file with a `~`. Its `PKG_RELEASE` goes as `amneziawg-tools`'s.
- [`sdk.sha256`](sdk.sha256): one SDK per target, each with its checksum and its path under
  `https://downloads.openwrt.org/releases/<release>/targets/`. A target's `sha256sums` file there has
  the checksum and the file name: write `<target>/<subtarget>/` before the name. A new target is a
  line here and an entry in [CI](.github/workflows/ci.yml).

Delete `build/` after changing a pin.

## Releasing

[docs/RELEASING.md](docs/RELEASING.md) says how a version of `slipmesh-openwrt` is released.

## License

MIT or Apache-2.0, at your option: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE). The
module and `awg` the build downloads and packages are GPL-2.0, and so are the patches to the module.
[`amneziawg.sh`](package/amneziawg-tools/files/amneziawg.sh) is Apache-2.0 and
[`amneziawg_watchdog`](package/amneziawg-tools/files/amneziawg_watchdog) GPL-2.0: both are OpenWrt's
files for WireGuard, changed for AmneziaWG. The files of
[`luci-proto-amneziawg`](package/luci-proto-amneziawg) are LuCI's for WireGuard, changed for AmneziaWG,
and Apache-2.0.

Each release of `slipmesh-openwrt` carries the licenses and notices of what is linked into the binary,
rendered by [cargo-about](https://embarkstudios.github.io/cargo-about/) from [`about.toml`](about.toml)
and [`about.hbs`](about.hbs).
