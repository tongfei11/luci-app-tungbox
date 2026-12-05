#!/usr/bin/env bash
set -euo pipefail

VM_DIR="${TUNGBOX_VM_DIR:-$HOME/.local/share/tungbox/openwrt-vm}"
PIDFILE="$VM_DIR/qemu.pid"

if [ ! -f "$PIDFILE" ]; then
  echo "OpenWrt VM is not running."
  exit 0
fi

pid="$(cat "$PIDFILE")"
if ! kill -0 "$pid" 2>/dev/null; then
  rm -f "$PIDFILE"
  echo "Removed stale OpenWrt VM PID file."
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
