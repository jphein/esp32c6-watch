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
# UNREADABLE CONFIG, REFUSED (names, key names and line numbers only, never a value or a path):
#   - an `include` in ANY layer (this tree's config, a parent's, CARGO_HOME's), in any spelling Cargo follows: a key
#     (`include = "x"`, an array, an array of inline tables), a table `[include]` or `[[include]]`, quoted or not
#     (`[["include"]]`, `[['include']]`); the included file is not followed, so a name could hide in it;
#   - a backslash in a quoted key or table name (`"\u0069nclude" = ...`, `[["incl\u0075de"]]`, `["\u0065nv"]`): TOML decodes
#     the escape, so the name could spell include or env; it is refused undecoded, never interpreted;
#   - an [env] line the parser does not read (a quoted key, [env."NAME"], a multi-line or triple-quoted value, a
#     stray line), in this tree's config or in a layer;
#   - a layer file that exists and cannot be read (a name could hide in it).
# MULTI-LINE VALUES: a value that goes on past its own line (an array, an inline table, a """ or ''' string) is tracked, in
# the refusal scan and in the parser alike, so a continuation line that looks like a table header or a key is part of the
# value and hides nothing. A multi-line value under [env] is still refused (the parser reads one-line values only).
# CRLF line endings and a UTF-8 byte-order mark on the first line are read like plain LF files (Cargo accepts both).
# Parent and home layers are walked from the physical path (pwd -P).
# Exit 0: all set, or LAN_ADDR_EXAMPLES_OK=1 (CI and example builds, which compile the documentation addresses on
#   purpose; a real build must NOT set it). Exit 1: names only, never a value: "lan-env: unset: NAME ..." and/or
#   "lan-env: defined in a parent or home cargo config: NAME ...". Exit 2: no config file, or LAN_VARS unreadable.
# LAN_ENV_ROOT=<dir> reads <dir>/.cargo/config.toml; LAN_ENV_CARGO_HOME=<dir> replaces $CARGO_HOME (tests).
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd) || exit 2
root=${LAN_ENV_ROOT:-$here}
cfg="$root/.cargo/config.toml"
proot=$(cd "$root" 2>/dev/null && pwd -P) || proot=$root   # parents are walked from the PHYSICAL path, as Cargo does
[ -f "$cfg" ] || { echo "lan-env: no $cfg" >&2; exit 2; }
vars=$(sed -n '/pub const LAN_VARS/,/^\];/p' "$here/crates/build-addr/src/lib.rs" | grep -o '"[A-Z_]*"' | tr -d '"')
[ -n "$vars" ] || { echo "lan-env: cannot read LAN_VARS from crates/build-addr" >&2; exit 2; }
if [ "${LAN_ADDR_EXAMPLES_OK:-}" = 1 ]; then
  echo "lan-env: LAN_ADDR_EXAMPLES_OK=1, documentation addresses allowed (never for a real build)"
  exit 0
fi
# scanfn: the multi-line value tracker, put in front of both awk programs below (one copy).
scanfn='  # Multi-line values: a line inside an open array, inline table or triple-quoted string is part of the value, never a
  # table header or a key (#155 r4: a "[build]" line inside a value hid every later line, an include among them).
  function scan(s,   i, n, c) {          # walk one piece of a value, updating instr (open triple quote) and depth
    n = length(s); i = 1
    while (i <= n) {
      c = substr(s, i, 1)
      if (instr != "") {
        if (instr == "\"\"\"" && c == "\\") { i += 2; continue }
        if (substr(s, i, 3) == instr) { instr = ""; i += 3; continue }
        i++; continue
      }
      if (c == "#") return
      if (substr(s, i, 3) == "\"\"\"") { instr = "\"\"\""; i += 3; continue }
      if (substr(s, i, 3) == "\047\047\047") { instr = "\047\047\047"; i += 3; continue }
      if (c == "\"") { i++; while (i <= n && substr(s, i, 1) != "\"") { if (substr(s, i, 1) == "\\") i++; i++ } i++; continue }
      if (c == "\047") { i++; while (i <= n && substr(s, i, 1) != "\047") i++; i++; continue }
      if (c == "[" || c == "{") depth++
      else if (c == "]" || c == "}") depth--
      i++
    }
  }
  function valuepart(l,   i, c, q) {     # the text after the first = outside quotes, or "" when there is none
    q = ""
    for (i = 1; i <= length(l); i++) {
      c = substr(l, i, 1)
      if (q != "") { if (c == "\\" && q == "\"") i++; else if (c == q) q = "" }
      else if (c == "\"" || c == "\047") q = c
      else if (c == "#") return ""
      else if (c == "=") return substr(l, i + 1)
    }
    return ""
  }
  function begin(l,   v) {               # a key line: does its value go on onto the next line?
    v = valuepart(l); instr = ""; depth = 0
    if (v != "") scan(v)
    cont = (instr != "" || depth > 0)
  }
'
# parse <file>: "NAME<TAB>VALUE<TAB>FORCE" for every [env] entry of one config file (VALUE may be empty; the last
# assignment of a name wins; FORCE is 1 only for the bare word true outside a string).
parse() {
  LC_ALL=C awk "$scanfn"'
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
  NR == 1 { sub(/^\357\273\277/, "") }   # a UTF-8 byte-order mark, which Cargo accepts, is not part of the first line
  { sub(/\r$/, "") }
  cont { scan($0); cont = (instr != "" || depth > 0); next }
  !/^[ \t]*(\[|#|$)/ { begin($0) }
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

# unreadable <file>: one line per problem, "include" for a top-level include key (Cargo would read another file, which
# this check does not follow) or "line N" for an [env] line the parser above cannot read (a quoted key, [env."NAME"],
# a multi-line or triple-quoted value, a stray line). Line numbers only, never a value.
unreadable() {
  LC_ALL=C awk "$scanfn"'
  function strip(v) { gsub(/"[^"]*"/, "\"\"", v); gsub(/\047[^\047]*\047/, "\047\047", v); return v }
  function keyescape(l,   i, c, q) {      # 1 when the key part of a line (up to the first = outside quotes) holds a backslash
    q = ""
    for (i = 1; i <= length(l); i++) {
      c = substr(l, i, 1)
      if (c == "\\") return 1
      if (q != "") { if (c == q) q = "" }
      else if (c == "\"" || c == "\047") q = c
      else if (c == "=") return 0
    }
    return 0
  }
  function okval(v, w,   t) {            # a complete value: "s", \047s\047, { ... } closed on this line, or a bare true/false
    if (v ~ /^"""/ || v ~ /^\047\047\047/) return 0
    if (v ~ /^"/)       return (v ~ /^"[^"]*"[ \t]*(#.*)?$/)
    if (v ~ /^\047/)    return (v ~ /^\047[^\047]*\047[ \t]*(#.*)?$/)
    if (v ~ /^\{/)      { t = strip(v); return (t ~ /^\{[^{}]*\}[ \t]*(#.*)?$/) }
    if (w == "bool")    return (v ~ /^(true|false)[ \t]*(#.*)?$/)
    return 0
  }
  BEGIN { mode = "top" }
  NR == 1 { sub(/^\357\273\277/, "") }   # a UTF-8 byte-order mark, which Cargo accepts, is not part of the first line
  { sub(/\r$/, "") }
  cont { scan($0); cont = (instr != "" || depth > 0); next }
  !/^[ \t]*(\[|#|$)/ { begin($0) }
  /^[ \t]*(#|$)/ { next }
  /^[ \t]*\[/ {
    h = $0; sub(/^[ \t]*\[/, "", h); sub(/\].*$/, "", h); gsub(/[ \t]/, "", h)
    if (h ~ /\\/) { print "escape " NR; mode = "other"; next }   # "\u0069nclude": TOML decodes escapes in a quoted name; not decoded here, so refused
    hq = h; gsub(/["\047]/, "", hq)       # Cargo reads a quoted header ([["include"]]) as the unquoted one
    if (hq ~ /^\[?include$/) { print "include"; mode = "other"; next }
    if (h == "env") mode = "env"
    else if (h ~ /^env\.[A-Za-z_][A-Za-z0-9_]*$/) mode = "sub"
    else { mode = "other"; if (h ~ /^["\047]?env["\047]?([.]|$)/) print "line " NR }
    next
  }
  {
    line = $0
    if (mode == "other") next
    if (mode == "top" && keyescape(line)) { print "escape " NR; next }
    if (line !~ /^[ \t]*[A-Za-z_][A-Za-z0-9_.]*[ \t]*=/) { if (mode != "top") print "line " NR; else if (line ~ /^[ \t]*["\047]?(env|include)/) print "line " NR; next }
    key = line; sub(/^[ \t]*/, "", key); sub(/[ \t]*=.*/, "", key)
    v = line; sub(/^[^=]*=[ \t]*/, "", v)
    if (mode == "top") {
      if (key == "include") { print "include"; next }
      if (key !~ /^env([.]|$)/) next
      if (key ~ /^env\.[A-Za-z_][A-Za-z0-9_]*(\.value)?$/) { if (!okval(v, "str")) print "line " NR }
      else if (key ~ /^env\.[A-Za-z_][A-Za-z0-9_]*\.(force|relative)$/) { if (!okval(v, "bool")) print "line " NR }
      else print "line " NR
    } else if (mode == "env") {
      if (key ~ /^[A-Za-z_][A-Za-z0-9_]*(\.value)?$/) { if (!okval(v, "str")) print "line " NR }
      else if (key ~ /^[A-Za-z_][A-Za-z0-9_]*\.(force|relative)$/) { if (!okval(v, "bool")) print "line " NR }
      else print "line " NR
    } else if (mode == "sub") {
      if (key == "value") { if (!okval(v, "str")) print "line " NR }
      else if (key == "force" || key == "relative") { if (!okval(v, "bool")) print "line " NR }
      else print "line " NR
    }
  }' "$1"
}
# This tree's own config: an include key, or an [env] line the parser cannot read, means a name could be defined where
# this check does not look: refuse (line numbers and the key name only).
refuse=
while IFS= read -r u; do
  [ -n "$u" ] || continue
  case "$u" in
    include) echo "lan-env: .cargo/config.toml has an include key, which this check does not follow: remove it"; refuse=1 ;;
    escape*) echo "lan-env: .cargo/config.toml: line ${u#escape } has a backslash in a quoted key or table name, which this check does not decode (it could spell include or env): write the name without quotes"; refuse=1 ;;
    *) echo "lan-env: .cargo/config.toml: cannot read $u under [env] (use NAME = \"value\", an inline table on one line, NAME.value / NAME.force, or [env.NAME])"; refuse=1 ;;
  esac
done < <(unreadable "$cfg")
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
layerbad=
layerinc=
layerunread=
chome=${LAN_ENV_CARGO_HOME:-${CARGO_HOME:-$HOME/.cargo}}
files=()
d=$(dirname "$proot")
while :; do files+=("$d/.cargo/config.toml" "$d/.cargo/config"); [ "$d" = / ] && break; d=$(dirname "$d"); done
files+=("$chome/config.toml" "$chome/config")
for f in "${files[@]}"; do
  [ -f "$f" ] || continue
  [ "$(readlink -f "$f")" = "$(readlink -f "$cfg")" ] && continue
  if [ ! -r "$f" ]; then layerunread=1; refuse=1; continue; fi   # it exists and cannot be read: a name could hide in it
  while IFS= read -r u; do
    case "$u" in
      "") ;;
      include) layerinc=1; refuse=1 ;;
      escape*) layerbad="$layerbad line ${u#escape }"; refuse=1 ;;
      *) layerbad="$layerbad line ${u#line }"; refuse=1 ;;
    esac
  done < <(unreadable "$f")
  for n in $(parse "$f" | cut -f1); do
    for v in $vars; do [ "$n" = "$v" ] && case " $layered " in *" $v "*) ;; *) layered="$layered $v" ;; esac; done
  done
done
[ -z "$missing" ] && [ -z "$layered" ] && [ -z "$refuse" ] && exit 0
[ -n "$missing" ] && echo "lan-env: unset:$missing"
[ -n "$layered" ] && echo "lan-env: defined in a parent or home cargo config:$layered"
[ -n "$layerinc" ] && echo "lan-env: a parent or home cargo config has an include, which this check does not follow: remove it"
[ -n "$layerunread" ] && echo "lan-env: a parent or home cargo config exists but cannot be read: fix its permissions or remove it"
[ -n "$layerbad" ] && echo "lan-env: a parent or home cargo config has an [env] line this check cannot read:$layerbad"
echo "lan-env: an unset name falls back to a documentation address that routes nowhere (an empty or example value counts as unset). Set them in .cargo/config.toml [env]" \
     "(see .cargo/config.example.toml); LAN_ADDR_EXAMPLES_OK=1 only for CI and example builds. Cargo merges every parent and home config: define the names only in this tree's .cargo/config.toml." >&2
exit 1
