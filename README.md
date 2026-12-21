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

The packages fit one OpenWrt release and one target: `apk` refuses the module on another kernel. In
`build/<target>/packages`:

```sh
ssh root@router1 'rm -rf /tmp/slipmesh && mkdir /tmp/slipmesh'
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
the BIRD template `router.conf.j2` for `router`. `mesh.yaml` holds the node's private key. A daemon
whose files are missing is not started; once they are there, it starts on the next `reload`,
`restart` or boot.

No tool writes the files for an `openwrt` node yet. The generator of
[talos-extensions](https://github.com/slipmesh/talos-extensions) writes the same ones for a `talos`
node. In a shell with `umask 077`, since the files hold the node's private key, make a copy of the
files of `slipmesh.yaml` for this step alone and write the router's node there as `platform: talos`.
Then, in the copy's directory and with [yq](https://github.com/mikefarah/yq):

```sh
slipmesh-taloscfg generate --in slipmesh.yaml --node router1
for file in mesh.yaml router.yaml router.conf.j2; do
  yq "select(.kind == \"ExtensionServiceConfig\") | .configFiles[] |
      select(.mountPath == \"/etc/talos-extensions/$file\") | .content" patches/router1.yaml > "$file"
done
ssh root@router1 mkdir -p /etc/talos-extensions
scp -O mesh.yaml router.yaml router.conf.j2 root@router1:/etc/talos-extensions/
ssh root@router1 service slipmesh reload
```

Then delete the copy.

```sh
service slipmesh reload    # starts what is new, restarts the daemon whose files changed
logread -e slipmesh        # what they log
birdc show protocols       # from the package bird3c
```

The service turns off the service `bird` of the package `bird3`: the two would share one control
socket. An `apk upgrade` that touches `bird3` starts that one again, even turned off: run
`service slipmesh restart` right after it. Removing the package leaves `bird` turned off, stops the
daemons, and leaves the links' interfaces and `router-lo` until a reboot.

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
