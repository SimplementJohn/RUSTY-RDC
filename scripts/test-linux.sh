#!/usr/bin/env bash
# Runs a command, `cargo test --workspace` when there is none, with what the tests need on Linux: a keyring of their own,
# empty and unlocked, never the one of the user. They need no screen.
#
#     scripts/test-linux.sh [command...]
#
# The tests also ping this computer. Where that is kept for the administrator:
#     sudo sysctl net.ipv4.ping_group_range='0 2147483647'
set -euo pipefail

[ $# -gt 0 ] || set -- cargo test --workspace --locked
home="$(mktemp -d)"
trap 'rm -rf "$home"' EXIT
export XDG_DATA_HOME="$home/data" XDG_CONFIG_HOME="$home/config" XDG_CACHE_HOME="$home/cache" XDG_RUNTIME_DIR="$home/run"
mkdir -p "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
mkdir -m 700 "$XDG_RUNTIME_DIR"
unset DISPLAY WAYLAND_DISPLAY
dbus-run-session -- bash -c '
  printf "tests" | gnome-keyring-daemon --unlock --components=secrets > /dev/null
  "$@"' tests "$@"
