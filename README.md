# openwrt

OpenWrt packages for a router that is a node of a [slipmesh](https://github.com/slipmesh) network.

| package | what it is |
| --- | --- |
| `kmod-amneziawg` | the AmneziaWG kernel module, with fixes from Linux's WireGuard |

## Building

Needs x86_64 Linux, the only one OpenWrt publishes its SDK for, with `curl`, `zstd` and the
[packages OpenWrt's build system asks for](https://openwrt.org/docs/guide-developer/toolchain/install-buildsystem).

```sh
make help                          # the targets there are
make module TARGET=armsr/armv8     # mediatek/filogic when left out
```

The last line printed is the path of the package. After it, `make repo` signs an index of it into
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
apk update && apk add kmod-amneziawg
```

The key is [`keys/slipmesh-openwrt.pem`](keys/slipmesh-openwrt.pem) of this repository. An upgrade of
OpenWrt keeps neither file nor the module: run these lines again after it, with the new release.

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
- [`package/amneziawg`](package/amneziawg): the module's version and checksum, `AWG_REF` and
  `PKG_HASH` in its `Makefile`, and its patches. They are those of
  [talos-kernel](https://github.com/slipmesh/talos-kernel): change both together, so that a router
  runs the module the Talos nodes run. Its patch 0004 is left out: it needs Linux 6.16, and OpenWrt
  25.12 has 6.12. Raise `PKG_RELEASE` with a change of the patches alone: `apk upgrade` goes by the
  version.
- [`sdk.sha256`](sdk.sha256): one SDK per target, each with its checksum and its path under
  `https://downloads.openwrt.org/releases/<release>/targets/`. A target's `sha256sums` file there has
  the checksum and the file name: write `<target>/<subtarget>/` before the name. A new target is a
  line here and an entry in [CI](.github/workflows/ci.yml).

Delete `build/` after changing a pin.

## License

MIT or Apache-2.0, at your option: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE). The
module the build downloads and packages is GPL-2.0, and so are the patches to it.
