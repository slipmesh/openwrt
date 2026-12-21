# openwrt

OpenWrt packages for a router that is a node of a [slipmesh](https://github.com/slipmesh) network.

| package | what it is |
| --- | --- |
| `kmod-amneziawg` | the AmneziaWG kernel module, with fixes from Linux's WireGuard |
| `amneziawg-tools` | `awg`, the netifd protocol `amneziawg` and `amneziawg_watchdog` |
| `luci-proto-amneziawg` | the protocol `amneziawg` in LuCI and a page of its status |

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

## Installing

[CI](.github/workflows/ci.yml) publishes the packages of `main`, signed, at
`https://slipmesh.github.io/openwrt/<release>/<target>/<subtarget>/`. Directories of earlier OpenWrt
releases stay there. A package fits one OpenWrt release and one target: `apk` refuses it on another
kernel. On the router, with its own release and target:

```sh
wget -O /etc/apk/keys/slipmesh-openwrt.pem https://slipmesh.github.io/openwrt/keys/slipmesh-openwrt.pem
echo https://slipmesh.github.io/openwrt/25.12.7/mediatek/filogic/packages.adb \
  > /etc/apk/repositories.d/slipmesh.list
apk update && apk add amneziawg-tools && service network restart
```

`apk add luci-proto-amneziawg` adds it to LuCI.

The key is [`keys/slipmesh-openwrt.pem`](keys/slipmesh-openwrt.pem) of this repository. An upgrade of
OpenWrt keeps neither file nor the packages: run these lines again after it, with the new release.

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
  `luci.mk` names it, `YY.DDD.SSSSS~hash` from its commit time in UTC. Its
  `PKG_RELEASE` goes as `amneziawg-tools`'s.
- [`sdk.sha256`](sdk.sha256): one SDK per target, each with its checksum and its path under
  `https://downloads.openwrt.org/releases/<release>/targets/`. A target's `sha256sums` file there has
  the checksum and the file name: write `<target>/<subtarget>/` before the name. A new target is a
  line here and an entry in [CI](.github/workflows/ci.yml).

Delete `build/` after changing a pin.

## License

MIT or Apache-2.0, at your option: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE). The
module and `awg` the build downloads and packages are GPL-2.0, and so are the patches to the module.
[`amneziawg.sh`](package/amneziawg-tools/files/amneziawg.sh) is Apache-2.0 and
[`amneziawg_watchdog`](package/amneziawg-tools/files/amneziawg_watchdog) GPL-2.0: both are OpenWrt's
files for WireGuard, changed for AmneziaWG. The files of
[`luci-proto-amneziawg`](package/luci-proto-amneziawg) are LuCI's for WireGuard, changed for AmneziaWG,
and Apache-2.0.
