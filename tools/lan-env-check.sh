#!/usr/bin/env bash
# lan-env-check.sh: a real firmware build must set every LAN build variable to a real value.
#
# Each variable in crates/build-addr LAN_VARS (OTA_URL, SCRY_HOST, MQTT_BROKER, STT_BRIDGE_IP, STORY_DAEMON_HOST,
# STORY_DAEMON_IP) falls back to an RFC 5737 documentation address when it is unset, which routes nowhere: the
# feature then fails on the device, quietly. This check makes it fail at build time instead. A variable counts as
# set when it has a non-empty value in the process environment or in the gitignored .cargo/config.toml, in any of
# Cargo's spellings of an [env] entry:
#     [env]  NAME = "v"  |  NAME = { value = "v", force = true }  |  NAME.value = "v"
#     env.NAME = "v"   (top level, before any table)          [env.NAME]  value = "v"
# A value that is itself a documentation placeholder (an address in 192.0.2.0/24, 198.51.100.0/24 or
# 203.0.113.0/24, or a host name ending .example, .invalid or .test, or example.com/.net/.org and their
# subdomains, a trailing dot ignored) counts as UNSET: copying the example config
# without editing it must not pass. The same rule is build_addr::is_example, which build.rs uses for its warning.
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
# "NAME<TAB>VALUE" for every string value the config gives an [env] entry (non-empty only).
pairs=$(awk '
  function strval(v,   m) {
    if (v ~ /^\{/) {
      if (match(v, /value[ \t]*=[ \t]*"[^"]*"/) || match(v, /value[ \t]*=[ \t]*'"'"'[^'"'"']*'"'"'/)) {
        m = substr(v, RSTART, RLENGTH); sub(/^[^"'"'"']*["'"'"']/, "", m); sub(/["'"'"']$/, "", m); return m
      }
      return ""
    }
    if (v ~ /^"/) { m = v; sub(/^"/, "", m); sub(/".*$/, "", m); return m }
    if (v ~ /^'"'"'/) { m = v; sub(/^'"'"'/, "", m); sub(/'"'"'.*$/, "", m); return m }
    return ""
  }
  function emit(name, v,   s) { s = strval(v); if (s != "") print name "\t" s }
  BEGIN { mode = "top" }
  /^[[:space:]]*\[/ {
    h = $0; sub(/^[[:space:]]*\[/, "", h); sub(/\].*$/, "", h); gsub(/[[:space:]]/, "", h)
    if (h == "env") mode = "env"
    else if (h ~ /^env\.[A-Za-z_][A-Za-z0-9_]*$/) { mode = "sub"; subname = substr(h, 5) }
    else mode = "other"
    next
  }
  /^[[:space:]]*[A-Za-z_][A-Za-z0-9_.]*[[:space:]]*=/ {
    key = $0; sub(/^[[:space:]]*/, "", key); sub(/[[:space:]]*=.*/, "", key)
    val = $0; sub(/^[^=]*=[[:space:]]*/, "", val)
    if (mode == "env") {
      if (key ~ /^[A-Za-z_][A-Za-z0-9_]*$/) emit(key, val)
      else if (key ~ /^[A-Za-z_][A-Za-z0-9_]*\.value$/) { sub(/\.value$/, "", key); emit(key, val) }
    } else if (mode == "top") {
      if (key ~ /^env\.[A-Za-z_][A-Za-z0-9_]*$/) emit(substr(key, 5), val)
      else if (key ~ /^env\.[A-Za-z_][A-Za-z0-9_]*\.value$/) { key = substr(key, 5); sub(/\.value$/, "", key); emit(key, val) }
    } else if (mode == "sub") {
      if (key == "value") emit(subname, val)
    }
  }' "$cfg")
# A documentation placeholder is not a setting (RFC 5737 ranges, reserved example host names).
is_example() {
  grep -qE '(^|[^0-9.])(192\.0\.2|198\.51\.100|203\.0\.113)\.[0-9]{1,3}([^0-9]|$)' <<<"$1" && return 0
  local h=${1#*://}; h=${h%%[:/?#]*}; h=${h,,}; h=${h%.}
  case "$h" in ?*.example|?*.invalid|?*.test|example.com|example.net|example.org|?*.example.com|?*.example.net|?*.example.org) return 0 ;; esac
  return 1
}
missing=
for v in $vars; do
  val=${!v:-}
  # A non-empty process value is the one Cargo builds with (a config [env] entry only fills in what the process
  # env lacks, unless it says force = true), so it decides alone: an example there is unset even when the config
  # holds a real value.
  if [ -n "$val" ]; then
    is_example "$val" && missing="$missing $v"
    continue
  fi
  cv=$(awk -F'\t' -v n="$v" '$1 == n { sub(/^[^\t]*\t/, ""); print }' <<<"$pairs" | tail -n 1)
  if [ -n "$cv" ] && ! is_example "$cv"; then continue; fi
  missing="$missing $v"
done
[ -z "$missing" ] && exit 0
echo "lan-env: unset:$missing"
echo "lan-env: each falls back to a documentation address that routes nowhere (an example value counts as unset). Set them in .cargo/config.toml [env]" \
     "(see .cargo/config.example.toml); LAN_ADDR_EXAMPLES_OK=1 only for CI and example builds." >&2
exit 1
