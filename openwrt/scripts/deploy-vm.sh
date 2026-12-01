#!/usr/bin/env bash
set -euo pipefail

# Cross-compile tungboxd (aarch64 musl) and deploy tungbox-service + luci-app-tungbox
# into the running OpenWrt 25.12 VM over SSH (127.0.0.1:2222).

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
SSH_HOST="${TUNGBOX_VM_HOST:-root@127.0.0.1}"
SSH_PORT="${TUNGBOX_VM_PORT:-2222}"
SSH_OPTS=(-p "$SSH_PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=5)

echo "[1/4] Cross-compiling tungboxd for aarch64-unknown-linux-musl..."
"$ROOT_DIR/openwrt/scripts/build-rust.sh" aarch64

BIN="$ROOT_DIR/openwrt/tungboxd/target/aarch64-unknown-linux-musl/release/tungboxd"

echo "[2/4] Preparing directories in OpenWrt VM (${SSH_HOST}:${SSH_PORT})..."
ssh "${SSH_OPTS[@]}" "$SSH_HOST" "mkdir -p /etc/tungbox/subscriptions /etc/tungbox/rulesets /tmp/tungbox /usr/share/luci/menu.d /usr/share/rpcd/acl.d /usr/share/rpcd/ucode /www/luci-static/resources/view/tungbox /lib/upgrade/keep.d"

echo "[3/4] Uploading tungboxd, service files, and LuCI views..."
tar -C "$ROOT_DIR/openwrt/tungboxd/target/aarch64-unknown-linux-musl/release" -cf - tungboxd \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "tar -C /usr/bin -xf - && chmod +x /usr/bin/tungboxd"

ssh "${SSH_OPTS[@]}" "$SSH_HOST" "cat > /etc/init.d/tungbox && chmod +x /etc/init.d/tungbox" \
  < "$ROOT_DIR/openwrt/tungbox-service/files/tungbox.init"
ssh "${SSH_OPTS[@]}" "$SSH_HOST" "[ -f /etc/config/tungbox ] || cat > /etc/config/tungbox" \
  < "$ROOT_DIR/openwrt/tungbox-service/files/tungbox.config"
ssh "${SSH_OPTS[@]}" "$SSH_HOST" "cat > /lib/upgrade/keep.d/tungbox" \
  < "$ROOT_DIR/openwrt/tungbox-service/files/tungbox.keep"

tar -C "$ROOT_DIR/openwrt/luci-app-tungbox/root" -cf - . \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "tar -C / -xf -"
tar -C "$ROOT_DIR/openwrt/luci-app-tungbox/htdocs" -cf - . \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "tar -C /www -xf -"

tar -C "$ROOT_DIR/openwrt/tungbox-service/files/rulesets" -cf - . \
  | ssh "${SSH_OPTS[@]}" "$SSH_HOST" "mkdir -p /usr/share/tungbox/rulesets && tar -C /usr/share/tungbox/rulesets -xf -"

echo "[4/4] Starting tungboxd and reloading LuCI / rpcd..."
ssh "${SSH_OPTS[@]}" "$SSH_HOST" "rm -rf /tmp/luci-indexcache /tmp/luci-modulecache && /etc/init.d/tungbox enable && /etc/init.d/tungbox restart && /etc/init.d/rpcd restart && /etc/init.d/uhttpd restart && sleep 1 && ubus call luci.tungbox status"

echo ""
echo "Deployment complete! Open LuCI at: http://127.0.0.1:8080 (Services -> TungBox)"
