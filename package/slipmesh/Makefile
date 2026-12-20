include $(TOPDIR)/rules.mk

PKG_NAME:=slipmesh
RELEASE:=v1.15.0-rc.0+sm.3
# As apk orders versions: 1.15.0_rc0_p3 is below 1.15.0_p1.
PKG_VERSION:=$(subst +sm.,_p,$(subst -beta.,_beta,$(subst -rc.,_rc,$(patsubst v%,%,$(RELEASE)))))
PKG_RELEASE:=1

PKG_LICENSE:=MIT OR Apache-2.0

# The suffix talos-extensions gives its binaries, and their checksums from its SHA256SUMS.
ifeq ($(ARCH),aarch64)
  BIN_ARCH:=arm64
  MESH_HASH:=b4525bce7afb25155b163eb12e10e87ded789c5f56c5fb264de044c3db33a689
  ROUTER_HASH:=cbfbb4ca19626f8e56a22a3e373a0eb26df89a668f5f38434bca1a733ee03ef5
else ifeq ($(ARCH),x86_64)
  BIN_ARCH:=amd64
  MESH_HASH:=4b0bdb55bc231381acd1c7511c6b4a11d139051cae8415b4388da1100a48ba64
  ROUTER_HASH:=ce4af43fd4d82985fa57c6fb709e69c07fe690cf7bf5ac14791369b754830523
endif

include $(INCLUDE_DIR)/package.mk

# The binaries are installed as released.
STRIP:=:
RSTRIP:=:

# asset <name in the release>,<sha256>
define asset
  define Download/$(1)
    FILE:=talos-extensions-$(RELEASE)-$(1)
    URL:=https://github.com/slipmesh/talos-extensions/releases/download/$(subst +,%2B,$(RELEASE))
    URL_FILE:=$(1)
    HASH:=$(2)
  endef
  $$(eval $$(call Download,$(1)))
endef

$(eval $(call asset,mesh-linux-$(BIN_ARCH),$(MESH_HASH)))
$(eval $(call asset,router-linux-$(BIN_ARCH),$(ROUTER_HASH)))
$(eval $(call asset,THIRD-PARTY-NOTICES,54d47373344024427f3031f70aad9270e9aec9e214cfdbcadfe7dcf71c25352c))
$(eval $(call asset,COPYRIGHT-musl,8d51fb83b8860aca6362ccf2b4eaa71362e7c2ca54c09cdaa5da18e419ef4a91))
$(eval $(call asset,COPYRIGHT-rust-std.html,626556344c12679d7cab2c1aa2ce80de01937b62c2c88c62f0650a469be18799))

define Package/slipmesh
  SECTION:=net
  CATEGORY:=Network
  TITLE:=slipmesh node: mesh links, OSPF and BGP
  DEPENDS:=@(aarch64||x86_64) +kmod-amneziawg +kmod-dummy
  # Of the routing feed, which the SDK does not hold. OpenWrt takes no name here without a version.
  EXTRA_DEPENDS:=bird3 (>=3)
endef

define Package/slipmesh/conffiles
/etc/talos-extensions/
endef

define Build/Prepare
endef

define Build/Compile
endef

ASSET:=$(DL_DIR)/talos-extensions-$(RELEASE)

define Package/slipmesh/install
	$(INSTALL_DIR) $(1)/usr/libexec/slipmesh
	$(INSTALL_BIN) $(ASSET)-mesh-linux-$(BIN_ARCH) $(1)/usr/libexec/slipmesh/mesh
	$(INSTALL_BIN) $(ASSET)-router-linux-$(BIN_ARCH) $(1)/usr/libexec/slipmesh/router
	$(LN) /usr/sbin/bird $(1)/usr/libexec/slipmesh/bird
	$(INSTALL_BIN) files/slipmesh $(1)/usr/libexec/slipmesh/slipmesh
	$(INSTALL_DIR) $(1)/usr/share/licenses/slipmesh
	$(INSTALL_DATA) $(ASSET)-THIRD-PARTY-NOTICES $(1)/usr/share/licenses/slipmesh/THIRD-PARTY-NOTICES
	$(INSTALL_DATA) $(ASSET)-COPYRIGHT-musl $(1)/usr/share/licenses/slipmesh/COPYRIGHT-musl
	$(INSTALL_DATA) $(ASSET)-COPYRIGHT-rust-std.html $(1)/usr/share/licenses/slipmesh/COPYRIGHT-rust-std.html
	$(INSTALL_DIR) $(1)/etc/init.d
	$(INSTALL_BIN) files/slipmesh.init $(1)/etc/init.d/slipmesh
endef

$(eval $(call BuildPackage,slipmesh))
