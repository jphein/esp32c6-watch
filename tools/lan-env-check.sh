#!/usr/bin/env bash
# lan-env-check.sh: a real firmware build must set every LAN build variable.
#
# Each variable in crates/build-addr LAN_VARS (OTA_URL, SCRY_HOST, MQTT_BROKER, STT_BRIDGE_IP, STORY_DAEMON_HOST,
# STORY_DAEMON_IP) falls back to an RFC 5737 documentation address when it is unset, which routes nowhere: the
# feature then fails on the device, quietly. This check makes it fail at build time instead. A variable counts as
# set when it has a non-empty value in the gitignored .cargo/config.toml [env] table or in the process environment.
#
# Exit 0: all set, or LAN_ADDR_EXAMPLES_OK=1 (CI and example builds, which compile the documentation addresses on
#   purpose; a real build must NOT set it). Exit 1: prints "lan-env: unset: NAME ..." (names only, never a value).
# Exit 2: no config file, or LAN_VARS cannot be read.
# LAN_ENV_ROOT=<dir> reads <dir>/.cargo/config.toml (tests).
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd) || exit 2
root=${LAN_ENV_ROOT:-$here}
cfg="$root/.cargo/config.toml"
[ -f "$cfg" ] || { echo "lan-env: no $cfg" >&2; exit 2; }
vars=$(sed -n '/pub const LAN_VARS/,/^\];/p' "$here/crates/build-addr/src/lib.rs" | grep -o '"[A-Z_]*"' | tr -d '"')
[ -n "$vars" ] || { echo "lan-env: cannot read LAN_VARS from crates/build-addr" >&2; exit 2; }
if [ "${LAN_ADDR_EXAMPLES_OK:-}" = 1 ]; then
  echo "lan-env: LAN_ADDR_EXAMPLES_OK=1, documentation addresses allowed (never for a real build)"
  exit 0
fi
# NAMES set to a non-empty value in the [env] table (one line per name; a comment, an empty string or an empty
# inline table is not a value).
inenv=$(awk '
  /^[[:space:]]*\[/ { sect = ($0 ~ /^[[:space:]]*\[env\][[:space:]]*(#.*)?$/) ; next }
  sect && /^[[:space:]]*[A-Za-z_][A-Za-z0-9_]*[[:space:]]*=/ {
    name = $0; sub(/^[[:space:]]*/, "", name); sub(/[[:space:]]*=.*/, "", name)
    val = $0; sub(/^[^=]*=[[:space:]]*/, "", val)
    if (val ~ /^(""|'"''"')/ || val == "" || val ~ /^#/) next
    if (val ~ /^\{/ && val !~ /value[[:space:]]*=[[:space:]]*["'"'"'][^"'"'"']/) next
    print name
  }' "$cfg")
missing=
for v in $vars; do
  [ -n "${!v:-}" ] && continue
  grep -qx "$v" <<<"$inenv" && continue
  missing="$missing $v"
done
[ -z "$missing" ] && exit 0
echo "lan-env: unset:$missing"
echo "lan-env: each falls back to a documentation address that routes nowhere. Set them in .cargo/config.toml [env]" \
     "(see .cargo/config.example.toml); LAN_ADDR_EXAMPLES_OK=1 only for CI and example builds." >&2
exit 1
