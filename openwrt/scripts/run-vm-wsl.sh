#!/usr/bin/env bash
set -euo pipefail

# Run the project's OpenWrt 25.12 x86_64 test VM from Ubuntu on WSL2.
# VM LAN: 192.168.1.1 | LuCI: http://127.0.0.1:8080 | SSH: ssh -p 2222 root@127.0.0.1

DEFAULT_OPENWRT_VER="25.12.6"
DEFAULT_KERNEL_SHA256="8f70595f3a6eec3112e007450a1a600153904deffa52ab368712342583cb387c"
DEFAULT_ROOTFS_GZ_SHA256="8c243392d09b960a9f0edbfd996153bec213435b0034e6b2db9437115c5178ec"

OPENWRT_VER="${OPENWRT_VER:-$DEFAULT_OPENWRT_VER}"
VM_DIR="${TUNGBOX_VM_DIR:-$HOME/.local/share/tungbox/openwrt-vm}"
PROXY_BIND_ADDR="${TUNGBOX_VM_PROXY_BIND:-127.0.0.1}"
ROOTFS_MIN_SIZE_MB="${TUNGBOX_VM_ROOTFS_MB:-256}"
BASE_URL="https://downloads.openwrt.org/releases/${OPENWRT_VER}/targets/x86/64"
KERNEL_NAME="openwrt-${OPENWRT_VER}-x86-64-generic-kernel.bin"
ROOTFS_GZ_NAME="openwrt-${OPENWRT_VER}-x86-64-generic-ext4-rootfs.img.gz"
if [ "$OPENWRT_VER" = "$DEFAULT_OPENWRT_VER" ]; then
  KERNEL_SHA256="${KERNEL_SHA256:-$DEFAULT_KERNEL_SHA256}"
  ROOTFS_GZ_SHA256="${ROOTFS_GZ_SHA256:-$DEFAULT_ROOTFS_GZ_SHA256}"
else
  KERNEL_SHA256="${KERNEL_SHA256:-}"
  ROOTFS_GZ_SHA256="${ROOTFS_GZ_SHA256:-}"
fi
KERNEL="$VM_DIR/$KERNEL_NAME"
ROOTFS_GZ="$VM_DIR/$ROOTFS_GZ_NAME"
ROOTFS="$VM_DIR/openwrt-${OPENWRT_VER}-rootfs.img"
PIDFILE="$VM_DIR/qemu.pid"
LOGFILE="$VM_DIR/serial.log"

for bin in qemu-system-x86_64 qemu-img curl sha256sum gzip e2fsck resize2fs; do
  command -v "$bin" >/dev/null || { echo "Missing dependency: $bin" >&2; exit 1; }
done

is_vm_pid() {
  local pid="$1"
  [[ "$pid" =~ ^[0-9]+$ ]] || return 1
  kill -0 "$pid" 2>/dev/null || return 1
  [ -r "/proc/$pid/cmdline" ] || return 1
  local cmdline
  cmdline="$(tr '\0' ' ' < "/proc/$pid/cmdline" 2>/dev/null || true)"
  [[ "$cmdline" == *"qemu-system-x86_64"* && "$cmdline" == *"$VM_DIR"* ]]
}

mkdir -p "$VM_DIR"
if [ -e "$PIDFILE" ]; then
  existing_pid="$(cat "$PIDFILE" 2>/dev/null || true)"
  if is_vm_pid "$existing_pid"; then
    echo "OpenWrt VM is already running (PID $existing_pid)." >&2
    exit 1
  fi
fi
rm -f "$PIDFILE"

resolve_upstream_sha256() {
  local name="$1" sums_file="$VM_DIR/openwrt-${OPENWRT_VER}-sha256sums"
  if [ ! -f "$sums_file" ]; then
    echo "Fetching official sha256sums for OpenWrt ${OPENWRT_VER}..." >&2
    curl --fail --location --retry 3 "$BASE_URL/sha256sums" -o "$sums_file.tmp"
    mv "$sums_file.tmp" "$sums_file"
  fi
  local hash
  hash="$(awk -v target="$name" '{ f=$2; sub(/^\*/, "", f); if (f == target) { print $1; exit } }' "$sums_file")"
  if [[ ! "$hash" =~ ^[0-9a-fA-F]{64}$ ]]; then
    echo "Unable to find SHA-256 checksum for $name in $BASE_URL/sha256sums; set KERNEL_SHA256/ROOTFS_GZ_SHA256 explicitly." >&2
    exit 1
  fi
  printf '%s' "$hash"
}

[ -n "$KERNEL_SHA256" ] || KERNEL_SHA256="$(resolve_upstream_sha256 "$KERNEL_NAME")"
[ -n "$ROOTFS_GZ_SHA256" ] || ROOTFS_GZ_SHA256="$(resolve_upstream_sha256 "$ROOTFS_GZ_NAME")"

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
# Grow the raw ext4 image only when smaller than ROOTFS_MIN_SIZE_MB so future
# larger official rootfs images do not fail qemu-img resize (which refuses to shrink).
min_rootfs_bytes=$((ROOTFS_MIN_SIZE_MB * 1024 * 1024))
cur_rootfs_bytes="$(stat -c%s "$ROOTFS")"
if [ "$cur_rootfs_bytes" -lt "$min_rootfs_bytes" ]; then
  qemu-img resize -f raw "$ROOTFS" "${ROOTFS_MIN_SIZE_MB}M" >/dev/null
fi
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
echo "  LuCI:  http://127.0.0.1:8080"
echo "  SSH:   ssh -p 2222 root@127.0.0.1"
echo "  Proxy: ${PROXY_BIND_ADDR}:7890"
echo "  Logs:  $LOGFILE"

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
  -netdev "user,id=lan,net=192.168.1.0/24,host=192.168.1.2,dhcpstart=192.168.1.100,hostfwd=tcp:127.0.0.1:8080-192.168.1.1:80,hostfwd=tcp:127.0.0.1:2222-192.168.1.1:22,hostfwd=tcp:${PROXY_BIND_ADDR}:7890-192.168.1.1:7890,hostfwd=udp:${PROXY_BIND_ADDR}:7890-192.168.1.1:7890" \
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
