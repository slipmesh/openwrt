include $(TOPDIR)/rules.mk

PKG_NAME:=luci-proto-amneziawg
# The LuCI revision of OpenWrt 25.12.7's feeds.conf.default, which the files are taken from, as
# luci.mk names one: YY.DDD.SSSSS, its commit time in UTC. GitHub renames a release's file with a `~`,
# so luci.mk's ~hash is left out; apk sorts it above the bare version, and .1 sorts above both.
PKG_VERSION:=26.351.65177.1
PKG_RELEASE:=1

PKG_LICENSE:=Apache-2.0

include $(INCLUDE_DIR)/package.mk

# LuCI's luci.mk is in LuCI's feed, which the SDK does not hold: this does what it does for a
# package of JavaScript and ucode.
define Package/luci-proto-amneziawg
  SECTION:=luci
  CATEGORY:=LuCI
  SUBMENU:=5. Protocols
  TITLE:=Support for AmneziaWG VPN
  DEPENDS:=+amneziawg-tools
  # Outside the SDK, and OpenWrt takes no name here without a version.
  EXTRA_DEPENDS:=luci-lib-uqr (>=0), resolveip (>=0), ucode (>=0)
  PKGARCH:=all
endef

define Package/luci-proto-amneziawg/description
  The LuCI protocol amneziawg and a status page of AmneziaWG interfaces.
endef

define Build/Compile
endef

define Package/luci-proto-amneziawg/install
	$(INSTALL_DIR) $(1)/www
	$(CP) ./htdocs/* $(1)/www/
	$(CP) ./root/* $(1)/
endef

define Package/luci-proto-amneziawg/postinst
[ -n "$${IPKG_INSTROOT}" ] || {
	rm -f /tmp/luci-indexcache.*
	rm -rf /tmp/luci-modulecache/
	/etc/init.d/rpcd reload 2>/dev/null
	exit 0
}
endef

$(eval $(call BuildPackage,luci-proto-amneziawg))
