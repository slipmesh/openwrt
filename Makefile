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

# curl's own --retry may start over, a new call goes on from the partial file.
build/$(SDK_FILE):
	mkdir -p $(@D)
	tries=0; until curl -fsSL -C - --speed-limit 50000 --speed-time 60 -o $@.part \
	  "https://downloads.openwrt.org/releases/$(OPENWRT_VERSION)/targets/$(SDK_FILE)"; \
	  do (( ++tries < 60 )); sleep 3; done
	mv $@.part $@

# The checksum is taken here, not at the download: CI restores the file from its cache.
$(SDK)/.unpacked: build/$(SDK_FILE)
	(cd build && grep -F "$(SDK_FILE)" ../sdk.sha256 | sha256sum -c) || { rm $<; exit 1; }
	mkdir -p $(@D)
	tar --zstd -xf $< -C $(@D) --strip-components=1
	touch $@

# A directory of package/ is named as the package it builds.
PACKAGES := $(notdir $(wildcard package/*))
APKS      = find $(SDK)/bin \( $(foreach p,$(PACKAGES),-name '$(p)-[0-9]*.apk' -o) -false \)

# Left to its defaults, the SDK builds every package it has. It runs each goal in a make of its own,
# and each redoes package/kernel/linux.
.PHONY: packages
packages: $(SDK)/.unpacked ## Build the packages for TARGET.
	cp -r package/* $(SDK)/package/
	printf '%s\n' '# CONFIG_ALL is not set' $(foreach p,$(PACKAGES),CONFIG_PACKAGE_$(p)=m) > $(SDK)/.config
	$(MAKE) -C $(SDK) defconfig
	$(APKS) -delete 2>/dev/null || true
	$(MAKE) -C $(SDK) package/compile
	@$(APKS) | grep -c . | grep -qx $(words $(PACKAGES)) || { echo 'the SDK built not all of: $(PACKAGES)' >&2; exit 1; }
	@$(APKS)

APK  := $(abspath $(SDK)/staging_dir/host/bin/apk)
REPO := build/repo/$(OPENWRT_VERSION)/$(TARGET)

ifneq ($(filter repo,$(MAKECMDGOALS)),)
  ifeq ($(and $(wildcard $(KEY)),$(wildcard $(PUBKEY))),)
    $(error repo needs KEY= and PUBKEY=, the files of the private and the public signing key)
  endif
endif

# Signs with the SDK's apk: apk 3 is seldom on the build machine.
.PHONY: repo
repo: ## After packages, sign an index of TARGET's packages with KEY into build/repo, check it with PUBKEY.
	rm -rf $(REPO) && mkdir -p $(REPO)
	$(APKS) -exec cp -t $(REPO) {} + 2>/dev/null || true
	@ls $(REPO)/*.apk >/dev/null 2>&1 || { echo 'no package for $(TARGET): run make packages first' >&2; exit 1; }
	cd $(REPO) && $(APK) mkndx --allow-untrusted --sign $(abspath $(KEY)) --output packages.adb *.apk
	rm -rf build/repo-keys && mkdir -p build/repo-keys && cp $(PUBKEY) build/repo-keys/
	$(APK) verify --keys-dir $(abspath build/repo-keys) $(REPO)/packages.adb
