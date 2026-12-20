# openwrt

OpenWrt packages for a router that is a node of a [slipmesh](https://github.com/slipmesh) network.

| package | what it is |
| --- | --- |
| `kmod-amneziawg` | the AmneziaWG kernel module, with fixes from Linux's WireGuard |
| `slipmesh` | the service `slipmesh`: the daemons `mesh` and `router` as [talos-extensions](https://github.com/slipmesh/talos-extensions) releases them. It brings `kmod-amneziawg`, `kmod-dummy` and OpenWrt's `bird3` |

## Building

Needs x86_64 Linux, the only one OpenWrt publishes its SDK for, with `curl`, `zstd` and the
[packages OpenWrt's build system asks for](https://openwrt.org/docs/guide-developer/toolchain/install-buildsystem).

```sh
make help                          # the targets there are
make packages TARGET=armsr/armv8   # mediatek/filogic when left out
```

The packages are in `build/<target>/packages`.

## Installing

The packages fit one OpenWrt release and one target: `apk` refuses the module on another kernel.

```sh
ssh root@router1 mkdir -p /tmp/slipmesh
scp -O kmod-amneziawg-*.apk slipmesh-*.apk root@router1:/tmp/slipmesh/
ssh root@router1 'apk update && apk add --allow-untrusted /tmp/slipmesh/*.apk'
```

`--allow-untrusted` is needed because the packages are not signed. An upgrade of OpenWrt takes them
away and keeps `/etc/talos-extensions`: install those built for the new release.

The firewall has to let the links in from the `wan` zone, at the `port` of each, and to pass what
they carry. With the interface prefix `mesh-` and one link at port 51820:

```sh
uci batch <<EOF
set firewall.slipmesh=zone
set firewall.slipmesh.name=mesh
add_list firewall.slipmesh.device=mesh-+
set firewall.slipmesh.input=ACCEPT
set firewall.slipmesh.output=ACCEPT
set firewall.slipmesh.forward=ACCEPT
set firewall.slipmesh_links=rule
set firewall.slipmesh_links.name=Allow-slipmesh
set firewall.slipmesh_links.src=wan
set firewall.slipmesh_links.proto=udp
add_list firewall.slipmesh_links.dest_port=51820
set firewall.slipmesh_links.target=ACCEPT
set firewall.lan_mesh=forwarding
set firewall.lan_mesh.src=lan
set firewall.lan_mesh.dest=mesh
set firewall.mesh_lan=forwarding
set firewall.mesh_lan.src=mesh
set firewall.mesh_lan.dest=lan
commit firewall
EOF
service firewall reload
```

## Running

The service reads three files in `/etc/talos-extensions`: `mesh.yaml` for `mesh`, `router.yaml` and
the BIRD template `router.conf.j2` for `router`. No tool writes them for an `openwrt` node yet. A
daemon starts once its files are there; after changing one:

```sh
service slipmesh reload    # restarts the daemon whose files changed
logread -e slipmesh        # what they log
birdc show protocols       # from the package bird3c
```

It turns off the service `bird` of the package `bird3`: the two would share one control socket. After
an upgrade of `bird3` run `service slipmesh restart`.

Removing the package stops the daemons; the links' interfaces and `router-lo` stay until a reboot.

## Pins

- [`Makefile`](Makefile): the OpenWrt release, `OPENWRT_VERSION`.
- [`package/amneziawg`](package/amneziawg): the module's version and checksum, `AWG_REF` and
  `PKG_HASH` in its `Makefile`, and its patches. They are those of
  [talos-kernel](https://github.com/slipmesh/talos-kernel): change both together, so that a router
  runs the module the Talos nodes run. Its patch 0004 is left out: it needs Linux 6.16, and OpenWrt
  25.12 has 6.12.
- [`package/slipmesh`](package/slipmesh): the talos-extensions release, `RELEASE`, and the checksums of
  its files.
- [`sdk.sha256`](sdk.sha256): one SDK per target, each with its checksum and its path under
  `https://downloads.openwrt.org/releases/<release>/targets/`. A target's `sha256sums` file there has
  the checksum and the file name: write `<target>/<subtarget>/` before the name. A new target is a
  line here and an entry in [CI](.github/workflows/ci.yml).

Delete `build/` after changing a pin.

## License

MIT or Apache-2.0, at your option: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE). The
module the build downloads and packages is GPL-2.0, and so are the patches to it. The
`slipmesh` package holds the licences of what its daemons are built from.
