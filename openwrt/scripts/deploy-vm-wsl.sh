#!/usr/bin/env bash
set -euo pipefail

# Build tungboxd for the OpenWrt x86_64 VM and deploy the service + LuCI files.
ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
SSH_HOST="${TUNGBOX_VM_HOST:-root@127.0.0.1}"
SSH_PORT="${TUNGBOX_VM_PORT:-2222}"
SSH_OPTS=(-p "$SSH_PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=5)

echo "[1/4] Cross-compiling tungboxd for x86_64 musl..."
BUILD_SCRIPT="$ROOT_DIR/openwrt/scripts/.build-rust-wsl.sh"
trap 'rm -f "$BUILD_SCRIPT"' EXIT
tr -d '\r' < "$ROOT_DIR/openwrt/scripts/build-rust.sh" > "$BUILD_SCRIPT"
bash "$BUILD_SCRIPT" x86_64
BIN="$ROOT_DIR/openwrt/tungboxd/target/x86_64-unknown-linux-musl/release/tungboxd"

echo "[2/4] Preparing OpenWrt VM directories..."
ssh "${SSH_OPTS[@]}" "$SSH_HOST" "mkdir -p /etc/tungbox/subscriptions /etc/tungbox/rulesets /tmp/tungbox /usr/share/luci/menu.d /usr/share/rpcd/acl.d /usr/share/rpcd/ucode /www/luci-static/resources/view/tungbox /lib/upgrade/keep.d"
ssh "${SSH_OPTS[@]}" "$SSH_HOST" "apk update && apk add sing-box ucode-mod-socket nftables-json ip-full curl ca-bundle"

echo "[3/4] Uploading tungboxd, service files, and LuCI views..."
tar -C "$(dirname "$BIN")" -cf - tungboxd \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "tar -C /usr/bin -xf - && chmod +x /usr/bin/tungboxd"
tr -d '\r' < "$ROOT_DIR/openwrt/tungbox-service/files/tungbox.init" \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "cat > /etc/init.d/tungbox && chmod +x /etc/init.d/tungbox"
tr -d '\r' < "$ROOT_DIR/openwrt/tungbox-service/files/tungbox.config" \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "[ -f /etc/config/tungbox ] || cat > /etc/config/tungbox"
tr -d '\r' < "$ROOT_DIR/openwrt/tungbox-service/files/tungbox.keep" \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "cat > /lib/upgrade/keep.d/tungbox"

tar -C "$ROOT_DIR/openwrt/luci-app-tungbox/root" -cf - . \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "tar -C / -xf -"
tar -C "$ROOT_DIR/openwrt/luci-app-tungbox/htdocs" -cf - . \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "tar -C /www -xf -"
tar -C "$ROOT_DIR/openwrt/tungbox-service/files/rulesets" -cf - . \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "mkdir -p /usr/share/tungbox/rulesets && tar -C /usr/share/tungbox/rulesets -xf -"
ssh "${SSH_OPTS[@]}" "$SSH_HOST" "chmod 0755 /usr/bin/tungboxd /etc/init.d/tungbox && chmod 0644 /etc/config/tungbox /lib/upgrade/keep.d/tungbox /usr/share/rpcd/ucode/tungbox.uc /usr/share/rpcd/acl.d/luci-app-tungbox.json /usr/share/luci/menu.d/luci-app-tungbox.json && find /www/luci-static/resources/view/tungbox -type f -exec chmod 0644 {} + && chmod 0644 /www/luci-static/resources/tungbox.css /www/luci-static/resources/tungbox-connectivity.css"

echo "[4/4] Starting tungboxd and reloading LuCI / rpcd..."
ssh "${SSH_OPTS[@]}" "$SSH_HOST" "rm -rf /tmp/luci-indexcache /tmp/luci-modulecache && /etc/init.d/tungbox enable && /etc/init.d/tungbox restart && /etc/init.d/rpcd restart && /etc/init.d/uhttpd restart && sleep 5 && ubus call luci.tungbox status"

echo "Deployment complete: http://127.0.0.1:8080 (Services -> TungBox)"
