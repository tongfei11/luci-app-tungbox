# Windows WSL2 OpenWrt test VM

The scripts in this guide run OpenWrt 25.12.6 x86_64 under QEMU from Ubuntu on WSL2.
They persist the VM disk under `~/.local/share/tungbox/openwrt-vm` inside Ubuntu. The isolated VM LAN address is `192.168.1.1`.

## One-time setup

In Ubuntu on WSL2, install the build and VM tools:

```sh
sudo apt update
sudo apt install -y qemu-system-x86 qemu-utils e2fsprogs curl ca-certificates build-essential pkg-config libssl-dev
```

Install Rust with rustup if it is not already available, then open a new shell:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## Start and deploy

From the repository in Ubuntu on WSL2:

```sh
bash openwrt/scripts/run-vm-wsl.sh
bash openwrt/scripts/deploy-vm-wsl.sh
```

The first VM start downloads the official kernel and ext4 root filesystem and verifies their SHA-256 checksums. Deployment builds `tungboxd` for x86_64 musl, installs the OpenWrt runtime dependencies, and copies the service and LuCI files.

- LuCI: <http://127.0.0.1:8080>
- SSH: `ssh -p 2222 root@127.0.0.1`
- LAN proxy: host port `7890` forwards to the VM's `192.168.1.1:7890`; clients on this PC use `127.0.0.1:7890`, and LAN clients use the Windows host's LAN IP at port `7890`.
- RPC smoke check: `ssh -p 2222 root@127.0.0.1 ubus call luci.tungbox status`

The VM starts with an empty root password. LuCI and SSH are forwarded only to localhost; proxy port `7890` is forwarded on the host's network interfaces.

## Stop

```sh
bash openwrt/scripts/stop-vm-wsl.sh
```
