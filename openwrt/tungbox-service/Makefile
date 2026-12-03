include $(TOPDIR)/rules.mk

PKG_NAME:=tungbox-service
PKG_VERSION:=0.1.0
PKG_RELEASE:=0332

PKG_LICENSE:=MIT
PKG_MAINTAINER:=TungBox

include $(INCLUDE_DIR)/package.mk

define Package/tungbox-service
  SECTION:=net
  CATEGORY:=Network
  TITLE:=TungBox OpenWrt management daemon and service files
  DEPENDS:=+sing-box +nftables-json +ip-full +curl +ca-bundle
endef

define Package/tungbox-service/description
  TungBox backend management daemon (Rust), procd init script, default UCI
  configuration, and sysupgrade keep list for OpenWrt 25.12+.
endef

define Package/tungbox-service/conffiles
/etc/config/tungbox
endef

define Build/Compile
	# Build tungboxd via openwrt/scripts/build-rust.sh or host Cargo musl target
	@echo "Using prebuilt or Cargo-built tungboxd binary"
endef

define Package/tungbox-service/install
	$(INSTALL_DIR) $(1)/usr/share/tungbox/rulesets
	$(INSTALL_DATA) ./files/rulesets/*.srs $(1)/usr/share/tungbox/rulesets/
	$(INSTALL_DIR) $(1)/usr/bin
	$(INSTALL_BIN) $(CURDIR)/../tungboxd/target/release/tungboxd $(1)/usr/bin/tungboxd

	$(INSTALL_DIR) $(1)/etc/init.d
	$(INSTALL_BIN) ./files/tungbox.init $(1)/etc/init.d/tungbox

	$(INSTALL_DIR) $(1)/etc/config
	$(INSTALL_CONF) ./files/tungbox.config $(1)/etc/config/tungbox

	$(INSTALL_DIR) $(1)/lib/upgrade/keep.d
	$(INSTALL_DATA) ./files/tungbox.keep $(1)/lib/upgrade/keep.d/tungbox

	$(INSTALL_DIR) $(1)/etc/tungbox/subscriptions
	$(INSTALL_DIR) $(1)/etc/tungbox/rulesets
endef

$(eval $(call BuildPackage,tungbox-service))
