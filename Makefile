# Builds the packages with OpenWrt's SDK, which runs on x86_64 Linux alone. build/ holds everything
# fetched and built: delete it after changing a pin.

include versions.env

SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.DEFAULT_GOAL := help
.DELETE_ON_ERROR:

# <target>/<subtarget>, as OpenWrt names them.
TARGETS := $(shell awk '{ sub("/[^/]*$$", "", $$2); print $$2 }' sdk.sha256)
TARGET  ?= mediatek/filogic
ifeq ($(filter $(TARGET),$(TARGETS)),)
  $(error TARGET=$(TARGET) has no SDK in sdk.sha256, take one of: $(TARGETS))
endif

SDK_FILE     := $(shell awk -v target='$(TARGET)/' 'index($$2, target) == 1 { print $$2 }' sdk.sha256)
SDK          := build/$(TARGET)/sdk
TALOS_KERNEL_DIR := build/talos-kernel
AWG_PACKAGE  := $(SDK)/package/amneziawg

.PHONY: help
help: ## Show this help.
	@awk 'BEGIN { FS = ":.*##" } /^[a-z-]+:.*##/ { printf "  %-8s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)
	@echo "TARGET is one of: $(TARGETS)"

build/$(SDK_FILE):
	mkdir -p $(@D)
	curl -fsSL -o $@ "https://downloads.openwrt.org/releases/$(OPENWRT_VERSION)/targets/$(SDK_FILE)"
	cd build && grep -F "$(SDK_FILE)" ../sdk.sha256 | sha256sum -c

$(SDK)/.unpacked: build/$(SDK_FILE)
	mkdir -p $(@D)
	tar --zstd -xf $< -C $(@D) --strip-components=1
	touch $@

$(TALOS_KERNEL_DIR).tar.gz:
	mkdir -p $(@D)
	curl -fsSL -o $@ "https://github.com/slipmesh/talos-kernel/archive/refs/tags/$(subst +,%2B,$(TALOS_KERNEL)).tar.gz"
	echo "$(TALOS_KERNEL_SHA256)  $@" | sha256sum -c

$(TALOS_KERNEL_DIR)/.unpacked: $(TALOS_KERNEL_DIR).tar.gz
	mkdir -p $(@D)
	tar -xzf $< -C $(@D) --strip-components=1
	touch $@

# 0004 takes `.exit_rtnl`, in Linux since 6.16.
# Left to its defaults, the SDK builds every package it has.
.PHONY: module
module: $(SDK)/.unpacked $(TALOS_KERNEL_DIR)/.unpacked ## Build kmod-amneziawg for TARGET.
	mkdir -p $(AWG_PACKAGE)/patches
	cp package/amneziawg/Makefile $(TALOS_KERNEL_DIR)/versions.env $(AWG_PACKAGE)/
	find $(TALOS_KERNEL_DIR)/patches/pkgs/amneziawg-pkg/patches -name '*.patch' \
	  ! -name 0004-device-use-exit-rtnl-in-netns-exit.patch -exec cp -t $(AWG_PACKAGE)/patches {} +
	printf '%s\n' '# CONFIG_ALL is not set' CONFIG_PACKAGE_kmod-amneziawg=m > $(SDK)/.config
	$(MAKE) -C $(SDK) defconfig
	$(MAKE) -C $(SDK) package/amneziawg/compile
	@find $(SDK)/bin -name 'kmod-amneziawg-*.apk' | grep .
