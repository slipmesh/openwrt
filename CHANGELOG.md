# Changelog

All notable changes to this project will be documented in this file.

This project adheres to [Keep a Changelog](https://keepachangelog.com/en/1.0.0/)
and follows [Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-23

### Breaking changes 💥

- Converge every openwrt node through sliplib-tool, as root or through sudo (#12)

### Added ✨

- Package the amneziawg kernel module (#1)
- Package the mesh and router daemons (#2)
- Publish a signed apk repository of the module (#5)
- Package amneziawg-tools with a netifd protocol handler (#6)
- Package luci-proto-amneziawg (#7)
- Add slipmesh-openwrt, which converges a router's mesh interfaces over ssh (#10)
- Render /etc/bird.conf from the tool's own template and reload bird with it (#13)
- Put the links in a fw4 zone, forward it to and from lan and open its ports from wan (#15)
- Plan every router before writing any, on sliplib v0.43.0's two passes (#18)

### Build system 🛠️

- Move to OpenWrt 25.12.7 (#4)
- Build the packages with one sdk goal (#9)

### CI/CD ⚙️

- Name the rust checks job checks, as the other rust repositories (#11)
- Call the shared workflows from SvarogLab/.github v4.1.1 (#17)
- Release slipmesh-openwrt from a release pull request (#26)

### Changed 🔧

- Reach the router through the ssh of the command line (#14)
- Take the peer's endpoint, name and allowed ips as sliplib v0.44.0 carries them (#21)
- Mask an error's secrets with sliplib v0.45.0 (#24)

### Documentation 📚

- Say which values --diff hides and that bird3 runs before the first run (#16)
- Gather the tool and the router's packages under one install section (#19)

### Fixed 🐛

- Refuse an awg option holding a backslash (#8)
- Mask the node's secrets in the errors of a plan and a write (#22)

### Miscellaneous 🧹

- Scaffold repository
- Hand dependency updates to renovate (#20)

### Reverts ⏪

- Package the mesh and router daemons (#3)

### Tests ✅

- Keep one test per break and pin what none caught (#23)
