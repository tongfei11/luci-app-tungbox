#!/usr/bin/env bash
set -euo pipefail

# Run the project's OpenWrt 25.12 x86_64 test VM from Ubuntu on WSL2.
# VM LAN: 192.168.1.1 | LuCI: http://127.0.0.1:8080 | SSH: ssh -p 2222 root@127.0.0.1

OPENWRT_VER="${OPENWRT_VER:-25.12.6}"
VM_DIR="${TUNGBOX_VM_DIR:-$HOME/.local/share/tungbox/openwrt-vm}"
BASE_URL="https://downloads.openwrt.org/releases/${OPENWRT_VER}/targets/x86/64"
KERNEL_NAME="openwrt-${OPENWRT_VER}-x86-64-generic-kernel.bin"
ROOTFS_GZ_NAME="openwrt-${OPENWRT_VER}-x86-64-generic-ext4-rootfs.img.gz"
KERNEL_SHA256="8f70595f3a6eec3112e007450a1a600153904deffa52ab368712342583cb387c"
ROOTFS_GZ_SHA256="8c243392d09b960a9f0edbfd996153bec213435b0034e6b2db9437115c5178ec"
KERNEL="$VM_DIR/$KERNEL_NAME"
ROOTFS_GZ="$VM_DIR/$ROOTFS_GZ_NAME"
ROOTFS="$VM_DIR/openwrt-${OPENWRT_VER}-rootfs.img"
PIDFILE="$VM_DIR/qemu.pid"
LOGFILE="$VM_DIR/serial.log"

for bin in qemu-system-x86_64 qemu-img curl sha256sum gzip e2fsck resize2fs; do
  command -v "$bin" >/dev/null || { echo "Missing dependency: $bin" >&2; exit 1; }
done

mkdir -p "$VM_DIR"
if [ -e "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
  echo "OpenWrt VM is already running (PID $(cat "$PIDFILE"))." >&2
  exit 1
fi
rm -f "$PIDFILE"

download_verified() {
  local name="$1" expected="$2" destination="$3"
  if [ ! -f "$destination" ] || [ "$(sha256sum "$destination" | cut -d' ' -f1)" != "$expected" ]; then
    rm -f "$destination" "$destination.tmp"
    echo "Downloading $name..."
    curl --fail --location --retry 3 "$BASE_URL/$name" -o "$destination.tmp"
    echo "$expected  $destination.tmp" | sha256sum --check --status || {
      rm -f "$destination.tmp"
      echo "Checksum verification failed: $name" >&2
      exit 1
    }
    mv "$destination.tmp" "$destination"
  fi
}

download_verified "$KERNEL_NAME" "$KERNEL_SHA256" "$KERNEL"
download_verified "$ROOTFS_GZ_NAME" "$ROOTFS_GZ_SHA256" "$ROOTFS_GZ"

if [ ! -f "$ROOTFS" ]; then
  gzip --decompress --stdout "$ROOTFS_GZ" > "$ROOTFS.tmp"
  mv "$ROOTFS.tmp" "$ROOTFS"
fi
qemu-img resize -f raw "$ROOTFS" 256M >/dev/null
set +e
e2fsck -f -p "$ROOTFS"
FSCK_STATUS=$?
set -e
if [ "$FSCK_STATUS" -gt 1 ]; then
  echo "Filesystem check failed for $ROOTFS (exit $FSCK_STATUS)" >&2
  exit 1
fi
resize2fs "$ROOTFS" >/dev/null

if [ -e /dev/kvm ] && [ -r /dev/kvm ] && [ -w /dev/kvm ]; then
  ACCEL_ARGS=(-accel kvm -cpu host)
else
  ACCEL_ARGS=(-accel tcg -cpu max)
fi

echo "Starting OpenWrt $OPENWRT_VER..."
echo "  LuCI: http://127.0.0.1:8080"
echo "  SSH:  ssh -p 2222 root@127.0.0.1"
echo "  Logs: $LOGFILE"

qemu-system-x86_64 \
  -daemonize \
  -pidfile "$PIDFILE" \
  -serial "file:$LOGFILE" \
  -display none \
  "${ACCEL_ARGS[@]}" \
  -machine q35 \
  -m 512 \
  -smp 2 \
  -kernel "$KERNEL" \
  -drive "file=$ROOTFS,format=raw,if=virtio" \
  -append "root=/dev/vda rootwait console=ttyS0,115200" \
  -netdev "user,id=lan,net=192.168.1.0/24,host=192.168.1.2,dhcpstart=192.168.1.100,hostfwd=tcp:127.0.0.1:8080-192.168.1.1:80,hostfwd=tcp:127.0.0.1:2222-192.168.1.1:22,hostfwd=tcp::7890-192.168.1.1:7890,hostfwd=udp::7890-192.168.1.1:7890" \
  -device virtio-net-pci,netdev=lan \
  -netdev "user,id=wan,net=10.0.2.0/24,host=10.0.2.2" \
  -device virtio-net-pci,netdev=wan

sleep 2
if ! kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
  echo "QEMU failed to start; inspect $LOGFILE" >&2
  rm -f "$PIDFILE"
  exit 1
fi
echo "OpenWrt VM started (PID $(cat "$PIDFILE"))."
