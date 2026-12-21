include $(TOPDIR)/rules.mk
include $(INCLUDE_DIR)/kernel.mk

PKG_NAME:=amneziawg
AWG_REF:=v3.1.20261113-02
# A package version takes no `-`.
PKG_VERSION:=$(subst -,.,$(patsubst v%,%,$(AWG_REF)))
PKG_RELEASE:=1

PKG_SOURCE:=amneziawg-$(AWG_REF).tar.gz
PKG_SOURCE_URL:=https://github.com/amnezia-vpn/amneziawg-linux-kernel-module/archive
PKG_SOURCE_URL_FILE:=$(AWG_REF).tar.gz
PKG_HASH:=92cadd8fc7e885a2d34b439e3844f2394ebfc9908a42e11dd993163f3e18d405
PKG_BUILD_DIR:=$(KERNEL_BUILD_DIR)/amneziawg-linux-kernel-module-$(patsubst v%,%,$(AWG_REF))

PKG_LICENSE:=GPL-2.0
PKG_LICENSE_FILES:=COPYING

include $(INCLUDE_DIR)/package.mk

define KernelPackage/amneziawg
  SUBMENU:=Network Support
  TITLE:=AmneziaWG secure network tunnel
  DEPENDS:= \
	+kmod-crypto-lib-chacha20poly1305 \
	+kmod-crypto-lib-curve25519 \
	+kmod-udptunnel4 \
	+kmod-udptunnel6
  FILES:=$(PKG_BUILD_DIR)/src/amneziawg.ko
  AUTOLOAD:=$(call AutoProbe,amneziawg)
endef

define Build/Compile
	$(KERNEL_MAKE) M="$(PKG_BUILD_DIR)/src" modules
endef

$(eval $(call KernelPackage,amneziawg))
