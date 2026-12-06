#!/usr/bin/env bash
set -euo pipefail

# Boot a local OpenWrt 25.12 ARM64 main-router VM on macOS via QEMU (HVF accelerated on Apple Silicon).
# - LuCI Web UI: http://127.0.0.1:8080  (root, empty password by default)
# - SSH:         ssh -p 2222 root@127.0.0.1
# - Dual NICs:   eth0 = LAN (192.168.1.1), eth1 = WAN (DHCP 10.0.2.x with internet access)

export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
VM_DIR="${TUNGBOX_VM_DIR:-$ROOT_DIR/.local-docs/openwrt-vm}"
OPENWRT_VER="${OPENWRT_VER:-25.12.6}"
BASE_URL="https://downloads.openwrt.org/releases/${OPENWRT_VER}/targets/armsr/armv8"
KERNEL_NAME="openwrt-${OPENWRT_VER}-armsr-armv8-generic-kernel.bin"
ROOTFS_GZ="openwrt-${OPENWRT_VER}-armsr-armv8-generic-ext4-rootfs.img.gz"
ROOTFS_IMG="$VM_DIR/openwrt-${OPENWRT_VER}-rootfs.img"
KERNEL_BIN="$VM_DIR/$KERNEL_NAME"

mkdir -p "$VM_DIR"

if ! command -v qemu-system-aarch64 >/dev/null 2>&1; then
  echo "qemu-system-aarch64 not found. Install it with: brew install qemu" >&2
  exit 1
fi

if [ ! -f "$KERNEL_BIN" ]; then
  echo "Downloading OpenWrt ${OPENWRT_VER} kernel..."
  curl -fL --progress-bar "$BASE_URL/$KERNEL_NAME" -o "$KERNEL_BIN.tmp"
  mv "$KERNEL_BIN.tmp" "$KERNEL_BIN"
fi

if [ ! -f "$ROOTFS_IMG" ]; then
  echo "Downloading OpenWrt ${OPENWRT_VER} ext4 rootfs..."
  curl -fL --progress-bar "$BASE_URL/$ROOTFS_GZ" -o "$VM_DIR/$ROOTFS_GZ.tmp"
  gunzip -c "$VM_DIR/$ROOTFS_GZ.tmp" > "$ROOTFS_IMG"
  rm -f "$VM_DIR/$ROOTFS_GZ.tmp"
  # Expand rootfs image to 256MB so apk + sing-box + subscriptions have plenty of room
  qemu-img resize -f raw "$ROOTFS_IMG" 256M >/dev/null
fi

ACCEL_ARGS=(-machine virt -cpu max)
if [ "$(uname -s)" = "Darwin" ] && [ "$(uname -m)" = "arm64" ]; then
  ACCEL_ARGS=(-machine virt,accel=hvf -cpu host)
fi

echo "Starting OpenWrt ${OPENWRT_VER} ARM64 VM..."
echo "  LuCI: http://127.0.0.1:8080"
echo "  SSH:  ssh -p 2222 root@127.0.0.1"
echo "  Exit: Ctrl-A then X"

exec qemu-system-aarch64 \
  "${ACCEL_ARGS[@]}" \
  -m 512 \
  -smp 2 \
  -nographic \
  -kernel "$KERNEL_BIN" \
  -drive "file=$ROOTFS_IMG,format=raw,if=virtio" \
  -append "root=/dev/vda rootwait console=ttyAMA0" \
  -netdev "user,id=lan,net=192.168.1.0/24,host=192.168.1.2,dhcpstart=192.168.1.100,hostfwd=tcp:127.0.0.1:8080-192.168.1.1:80,hostfwd=tcp:127.0.0.1:2222-192.168.1.1:22" \
  -device virtio-net-pci,netdev=lan \
  -netdev "user,id=wan,net=10.0.2.0/24,host=10.0.2.2" \
  -device virtio-net-pci,netdev=wan
