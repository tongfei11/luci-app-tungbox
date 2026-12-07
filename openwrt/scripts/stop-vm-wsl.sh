#!/usr/bin/env bash
set -euo pipefail

VM_DIR="${TUNGBOX_VM_DIR:-$HOME/.local/share/tungbox/openwrt-vm}"
PIDFILE="$VM_DIR/qemu.pid"

if [ ! -f "$PIDFILE" ]; then
  echo "OpenWrt VM is not running."
  exit 0
fi

pid="$(cat "$PIDFILE" 2>/dev/null || true)"
if [[ ! "$pid" =~ ^[0-9]+$ ]] || ! kill -0 "$pid" 2>/dev/null; then
  rm -f "$PIDFILE"
  echo "Removed stale OpenWrt VM PID file."
  exit 0
fi

cmdline="$(tr '\0' ' ' < "/proc/$pid/cmdline" 2>/dev/null || true)"
if [[ "$cmdline" != *"qemu-system-x86_64"* || "$cmdline" != *"$VM_DIR"* ]]; then
  rm -f "$PIDFILE"
  echo "PID $pid does not match the OpenWrt VM process; removed stale PID file without sending signal."
  exit 0
fi

kill -INT "$pid"
for _ in {1..10}; do
  if ! kill -0 "$pid" 2>/dev/null; then
    rm -f "$PIDFILE"
    echo "OpenWrt VM stopped."
    exit 0
  fi
  sleep 1
done

echo "OpenWrt VM did not stop after SIGINT; it may still be shutting down." >&2
exit 1
