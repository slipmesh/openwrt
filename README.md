# openwrt

OpenWrt packages for a router that is a node of a [slipmesh](https://github.com/slipmesh) network.

| package | what it is |
| --- | --- |
| `kmod-amneziawg` | the AmneziaWG kernel module, from the source and patches [talos-kernel](https://github.com/slipmesh/talos-kernel) pins |

## Building

Needs x86_64 Linux, the only one OpenWrt publishes its SDK for, with `curl`, `zstd` and the
[packages OpenWrt's build system asks for](https://openwrt.org/docs/guide-developer/toolchain/install-buildsystem).

```sh
make help                          # the targets there are
make module TARGET=armsr/armv8     # mediatek/filogic when left out
```

The last line printed is the path of the package.

## Installing

A package fits one OpenWrt release and one target: `apk` refuses it on another kernel. Upgrade the
router and the module together.

```sh
scp -O kmod-amneziawg-*.apk root@router1:/tmp/
ssh root@router1 'apk update && apk add --allow-untrusted /tmp/kmod-amneziawg-*.apk'
```

`--allow-untrusted` is needed because the package is not signed.

## Pins

- [`versions.env`](versions.env): the OpenWrt release, and the talos-kernel release the module's
  source and patches come from, with the checksum of its source archive.
- [`sdk.sha256`](sdk.sha256): one SDK per target, each with its checksum and its path under
  `https://downloads.openwrt.org/releases/<release>/targets/`. A target's `sha256sums` file there has
  the checksum and the file name: write `<target>/<subtarget>/` before the name. A new target is a
  line here and an entry in [CI](.github/workflows/ci.yml).

Delete `build/` after changing a pin.

talos-kernel's patch 0004 is left out: it needs Linux 6.16, and OpenWrt 25.12 has 6.12.

## License

MIT or Apache-2.0, at your option: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE). The
module the build downloads and packages is GPL-2.0.
