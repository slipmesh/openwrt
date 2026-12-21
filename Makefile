# Builds the packages with OpenWrt's SDK, which runs on x86_64 Linux alone. build/ holds everything
# fetched and built: delete it after changing a pin.

# A module loads only into the kernel of its own release. Changing it means replacing the lines of
# sdk.sha256.
OPENWRT_VERSION := 25.12.7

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

SDK_FILE := $(shell awk -v target='$(TARGET)/' 'index($$2, target) == 1 { print $$2 }' sdk.sha256)
SDK      := build/$(TARGET)/sdk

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

# Left to its defaults, the SDK builds every package it has.
.PHONY: packages
packages: $(SDK)/.unpacked ## Build the packages for TARGET into build/TARGET/packages.
	cp -r package/amneziawg package/slipmesh $(SDK)/package/
	printf '%s\n' '# CONFIG_ALL is not set' CONFIG_PACKAGE_slipmesh=m > $(SDK)/.config
	$(MAKE) -C $(SDK) defconfig
	$(MAKE) -C $(SDK) package/slipmesh/compile
	mkdir -p build/$(TARGET)/packages
	rm -f build/$(TARGET)/packages/*.apk
	find $(SDK)/bin '(' -name 'kmod-amneziawg-*.apk' -o -name 'slipmesh-*.apk' ')' \
	  -exec cp -vt build/$(TARGET)/packages {} +
# The SDK leaves out without a word a package whose dependencies it cannot meet.
	ls build/$(TARGET)/packages/kmod-amneziawg-*.apk build/$(TARGET)/packages/slipmesh-*.apk
