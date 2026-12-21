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
.PHONY: module
module: $(SDK)/.unpacked ## Build kmod-amneziawg for TARGET.
	cp -r package/amneziawg $(SDK)/package/
	printf '%s\n' '# CONFIG_ALL is not set' CONFIG_PACKAGE_kmod-amneziawg=m > $(SDK)/.config
	$(MAKE) -C $(SDK) defconfig
	find $(SDK)/bin -name 'kmod-amneziawg-*.apk' -delete 2>/dev/null || true
	$(MAKE) -C $(SDK) package/amneziawg/compile
	@find $(SDK)/bin -name 'kmod-amneziawg-*.apk' | grep .

APK  := $(abspath $(SDK)/staging_dir/host/bin/apk)
REPO := build/repo/$(OPENWRT_VERSION)/$(TARGET)

ifneq ($(filter repo,$(MAKECMDGOALS)),)
  ifeq ($(and $(wildcard $(KEY)),$(wildcard $(PUBKEY))),)
    $(error repo needs KEY= and PUBKEY=, the files of the private and the public signing key)
  endif
endif

# Signs with the SDK's apk: apk 3 is seldom on the build machine.
.PHONY: repo
repo: ## After module, sign an index of TARGET's packages with KEY into build/repo, check it with PUBKEY.
	rm -rf $(REPO) && mkdir -p $(REPO)
	find $(SDK)/bin -name 'kmod-amneziawg-*.apk' -exec cp -t $(REPO) {} + 2>/dev/null || true
	@ls $(REPO)/*.apk >/dev/null 2>&1 || { echo 'no package for $(TARGET): run make module first' >&2; exit 1; }
	cd $(REPO) && $(APK) mkndx --allow-untrusted --sign $(abspath $(KEY)) --output packages.adb *.apk
	rm -rf build/repo-keys && mkdir -p build/repo-keys && cp $(PUBKEY) build/repo-keys/
	$(APK) verify --keys-dir $(abspath build/repo-keys) $(REPO)/packages.adb
