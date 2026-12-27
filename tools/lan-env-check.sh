#!/usr/bin/env bash
# lan-env-check.sh: a real firmware build must set every LAN build variable to a real value.
#
# Each variable in crates/build-addr LAN_VARS (OTA_URL, SCRY_HOST, MQTT_BROKER, STT_BRIDGE_IP, STORY_DAEMON_HOST,
# STORY_DAEMON_IP) falls back to an RFC 5737 documentation address when it is unset, which routes nowhere: the
# feature then fails on the device, quietly. This check makes it fail at build time instead.
#
# WHICH VALUE CARGO BUILDS WITH (measured with a probe crate): an [env] entry in .cargo/config.toml only fills in
# a variable the process environment does not have, unless the entry says `force = true`.
#   force = true                      -> the config value decides; the process value is ignored (even an empty one)
#   no force, variable set in process -> the process value decides, EMPTY INCLUDED (set-but-empty is empty)
#   no force, variable not set        -> the config value
# The check follows that, and the deciding value must be non-empty and not an example, or the variable is UNSET.
# Cargo's spellings of an [env] entry are read:
#     [env]  NAME = "v"  |  NAME = { value = "v", force = true }  |  NAME.value = "v"  |  NAME.force = true
#     env.NAME = "v"   (top level, before any table)          [env.NAME]  value = "v"  force = true
# An example value is an address in 192.0.2.0/24, 198.51.100.0/24 or 203.0.113.0/24, a host name ending .example,
# .invalid or .test, or example.com/.net/.org and their subdomains, a trailing dot ignored: copying the example
# config without editing it must not pass. The same rule is build_addr::is_example, which build.rs uses.
#
# OTHER CONFIG LAYERS: Cargo also reads .cargo/config.toml (and the older .cargo/config) in every parent directory
# of the build tree and in $CARGO_HOME (default ~/.cargo), merged with the nearest winning. This check does NOT
# merge them: it reads only this tree's .cargo/config.toml, and REFUSES when any of those other files defines one of
# the six names under [env] (names only, never a path or a value). Not read: `cargo --config` on the command line,
# CARGO_* settings that move the config search.
#
# Exit 0: all set, or LAN_ADDR_EXAMPLES_OK=1 (CI and example builds, which compile the documentation addresses on
#   purpose; a real build must NOT set it). Exit 1: names only, never a value: "lan-env: unset: NAME ..." and/or
#   "lan-env: defined in a parent or home cargo config: NAME ...". Exit 2: no config file, or LAN_VARS unreadable.
# LAN_ENV_ROOT=<dir> reads <dir>/.cargo/config.toml; LAN_ENV_CARGO_HOME=<dir> replaces $CARGO_HOME (tests).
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
# parse <file>: "NAME<TAB>VALUE<TAB>FORCE" for every [env] entry of one config file (VALUE may be empty; the last
# assignment of a name wins; FORCE is 1 only for the bare word true outside a string).
parse() {
  awk '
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
  function isforce(v,   t) {            # the bare word true, outside any string, as the force value
    if (v ~ /^\{/) {
      t = v; gsub(/"[^"]*"/, "\"\"", t); gsub(/'"'"'[^'"'"']*'"'"'/, "'"'"''"'"'", t)
      return (t ~ /[{,][ \t]*force[ \t]*=[ \t]*true[ \t]*([,}]|$)/) ? 1 : 0
    }
    return (v ~ /^true[ \t]*(#.*)?$/) ? 1 : 0
  }
  function setval(n, v) { names[n] = 1; val[n] = strval(v); if (v ~ /^\{/) frc[n] = isforce(v) }
  function setfrc(n, v) { names[n] = 1; frc[n] = isforce(v) }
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
    v = $0; sub(/^[^=]*=[[:space:]]*/, "", v)
    if (mode == "env") {
      if (key ~ /^[A-Za-z_][A-Za-z0-9_]*$/) setval(key, v)
      else if (key ~ /^[A-Za-z_][A-Za-z0-9_]*\.value$/) { sub(/\.value$/, "", key); setval(key, v) }
      else if (key ~ /^[A-Za-z_][A-Za-z0-9_]*\.force$/) { sub(/\.force$/, "", key); setfrc(key, v) }
    } else if (mode == "top") {
      if (key ~ /^env\.[A-Za-z_][A-Za-z0-9_]*$/) setval(substr(key, 5), v)
      else if (key ~ /^env\.[A-Za-z_][A-Za-z0-9_]*\.value$/) { key = substr(key, 5); sub(/\.value$/, "", key); setval(key, v) }
      else if (key ~ /^env\.[A-Za-z_][A-Za-z0-9_]*\.force$/) { key = substr(key, 5); sub(/\.force$/, "", key); setfrc(key, v) }
    } else if (mode == "sub") {
      if (key == "value") { names[subname] = 1; val[subname] = strval(v) }
      else if (key == "force") setfrc(subname, v)
    }
  }
  END { for (n in names) printf "%s\t%s\t%d\n", n, val[n], frc[n] + 0 }' "$1"
}
pairs=$(parse "$cfg")
# A documentation placeholder is not a setting (RFC 5737 ranges, reserved example host names).
is_example() {
  grep -qE '(^|[^0-9.])(192\.0\.2|198\.51\.100|203\.0\.113)\.[0-9]{1,3}([^0-9]|$)' <<<"$1" && return 0
  local h=${1#*://}; h=${h%%[:/?#]*}; h=${h,,}; h=${h%.}
  case "$h" in ?*.example|?*.invalid|?*.test|example.com|example.net|example.org|?*.example.com|?*.example.net|?*.example.org) return 0 ;; esac
  return 1
}
missing=
for v in $vars; do
  line=$(awk -F'\t' -v n="$v" '$1 == n' <<<"$pairs" | tail -n 1)
  cv=$(cut -f2 <<<"$line"); cf=$(cut -f3 <<<"$line")
  if [ "$cf" = 1 ]; then
    eff=$cv                                   # force = true: the config decides, whatever the process holds
  elif [ -n "${!v+x}" ]; then
    eff=${!v}                                 # set in the process (empty included): Cargo uses it as it is
  else
    eff=$cv
  fi
  if [ -n "$eff" ] && ! is_example "$eff"; then continue; fi
  missing="$missing $v"
done
# The other config layers Cargo reads: refused when one defines a LAN name (names only).
layered=
chome=${LAN_ENV_CARGO_HOME:-${CARGO_HOME:-$HOME/.cargo}}
files=()
d=$(dirname "$root")
while :; do files+=("$d/.cargo/config.toml" "$d/.cargo/config"); [ "$d" = / ] && break; d=$(dirname "$d"); done
files+=("$chome/config.toml" "$chome/config")
for f in "${files[@]}"; do
  [ -f "$f" ] || continue
  [ "$(readlink -f "$f")" = "$(readlink -f "$cfg")" ] && continue
  for n in $(parse "$f" | cut -f1); do
    for v in $vars; do [ "$n" = "$v" ] && case " $layered " in *" $v "*) ;; *) layered="$layered $v" ;; esac; done
  done
done
[ -z "$missing" ] && [ -z "$layered" ] && exit 0
[ -n "$missing" ] && echo "lan-env: unset:$missing"
[ -n "$layered" ] && echo "lan-env: defined in a parent or home cargo config:$layered"
echo "lan-env: an unset name falls back to a documentation address that routes nowhere (an empty or example value counts as unset). Set them in .cargo/config.toml [env]" \
     "(see .cargo/config.example.toml); LAN_ADDR_EXAMPLES_OK=1 only for CI and example builds. Cargo merges every parent and home config: define the names only in this tree's .cargo/config.toml." >&2
exit 1
