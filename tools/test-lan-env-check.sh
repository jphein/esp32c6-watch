#!/usr/bin/env bash
# test-lan-env-check.sh: rows for tools/lan-env-check.sh (a real build must set all six LAN variables) and for the
# wiring that makes that check bite. Each row builds a throwaway root with its own .cargo/config.toml.
# Exit 0 all rows pass, 1 a row failed, 2 environment.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
CHECK="$PWD/tools/lan-env-check.sh"
SIX="OTA_URL SCRY_HOST MQTT_BROKER STT_BRIDGE_IP STORY_DAEMON_HOST STORY_DAEMON_IP"
base=${TMPDIR:-${XDG_CACHE_HOME:-$HOME/.cache}}; mkdir -p "$base" || exit 2
work=$(mktemp -d "$base/lan-env-test.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
fail=0
ok()  { echo "ok   $1"; }
bad() { echo "FAIL $1"; fail=1; }
mkroot() {   # mkroot <vars-to-set...>: config.toml [env] with those vars; values are distinctive
  rm -rf "$work/r"; mkdir -p "$work/r/.cargo"
  { echo '[env]'; echo 'ESP_LOG="info"'; for v in "$@"; do echo "$v=\"VAL_$v\""; done; } >"$work/r/.cargo/config.toml"
}
run() {   # run <env-assignments...>: runs the check in the throwaway root; sets OUT and RC
  OUT=$(env -i HOME="$HOME" PATH="$PATH" LAN_ENV_ROOT="$work/r" LAN_ENV_CARGO_HOME="$work/nohome" "$@" "$CHECK" 2>&1); RC=$?
}
mkroot; run
[ $RC -eq 1 ] && ok "nothing set: red" || bad "nothing set: red (rc=$RC)"
for v in $SIX; do grep -q "$v" <<<"$OUT" || bad "nothing set: the report names $v"; done
mkroot $SIX; run
[ $RC -eq 0 ] && ok "all six in the config: green" || bad "all six in the config: green (rc=$RC)"
mkroot SCRY_HOST; run OTA_URL=x MQTT_BROKER=x STT_BRIDGE_IP=x STORY_DAEMON_HOST=x STORY_DAEMON_IP=x
[ $RC -eq 0 ] && ok "some in the config, rest in the process env: green" || bad "split config and env: green (rc=$RC)"
mkroot OTA_URL SCRY_HOST MQTT_BROKER STT_BRIDGE_IP STORY_DAEMON_IP; run
{ [ $RC -eq 1 ] && grep -q STORY_DAEMON_HOST <<<"$OUT" && ! grep -q SCRY_HOST <<<"$OUT"; } && ok "one missing: red, names only that one" || bad "one missing: red, names only it (rc=$RC)"
mkroot; run LAN_ADDR_EXAMPLES_OK=1
[ $RC -eq 0 ] && ok "switch LAN_ADDR_EXAMPLES_OK=1: green" || bad "switch: green (rc=$RC)"
mkroot; run LAN_ADDR_EXAMPLES_OK=0
[ $RC -eq 1 ] && ok "switch =0 is not the switch: red" || bad "switch =0: red (rc=$RC)"
mkroot $SIX; sed -i 's/^STORY_DAEMON_HOST=.*/STORY_DAEMON_HOST=""/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q STORY_DAEMON_HOST <<<"$OUT"; } && ok "an empty STORY_DAEMON_HOST counts as unset: red" || bad "empty STORY_DAEMON_HOST: red (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/# SCRY_HOST="x"/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT"; } && ok "a commented-out line is not set: red" || bad "commented-out line: red (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST="VAL_LEAK"/;s/^OTA_URL=.*/# OTA_URL="VAL_LEAK"/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && ! grep -q VAL_ <<<"$OUT"; } && ok "the report never echoes a value" || bad "the report echoes a value (rc=$RC)"
mkroot; printf '[other]\nSCRY_HOST="VAL_x"\nOTA_URL="VAL_x"\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT"; } && ok "a variable in another table is not set: red" || bad "variable in another table: red (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST = { value = "", force = true }/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT"; } && ok "an inline table with an empty value is not set: red" || bad "empty inline table: red (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST = { value = "VAL_x", force = true }/' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "an inline table with a value is set: green" || bad "inline table with a value: green (rc=$RC)"
# documentation values are placeholders, not settings (RFC 5737 ranges, and the reserved example host names)
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST="192.0.2.10:7787"/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT" && ! grep -q 192.0.2 <<<"$OUT"; } && ok "a 192.0.2.x value counts as unset: red, value not echoed" || bad "192.0.2.x value: red (rc=$RC)"
mkroot $SIX; sed -i 's|^OTA_URL=.*|OTA_URL="http://198.51.100.1:8000/watch.bin"|' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q OTA_URL <<<"$OUT"; } && ok "a 198.51.100.x URL counts as unset: red" || bad "198.51.100.x URL: red (rc=$RC)"
mkroot $SIX; sed -i 's/^STT_BRIDGE_IP=.*/STT_BRIDGE_IP="203.0.113.7"/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q STT_BRIDGE_IP <<<"$OUT"; } && ok "a 203.0.113.x value counts as unset: red" || bad "203.0.113.x value: red (rc=$RC)"
mkroot $SIX; sed -i 's/^STORY_DAEMON_HOST=.*/STORY_DAEMON_HOST="story-daemon.example"/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q STORY_DAEMON_HOST <<<"$OUT"; } && ok "the reserved .example host counts as unset: red" || bad ".example host: red (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST="1192.0.2.10:7787"/' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a digit before 192.0.2 makes it another address: green" || bad "1192.0.2.x: green (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST="x.192.0.2.10:7787"/' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a dot before 192.0.2 makes it another address: green" || bad "x.192.0.2.x: green (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST="192.0.2.1000:7787"/' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a four-digit last octet is not a documentation address: green" || bad "192.0.2.1000: green (rc=$RC)"
mkroot $SIX; sed -i 's/^STORY_DAEMON_HOST=.*/STORY_DAEMON_HOST="host.invalid"/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q STORY_DAEMON_HOST <<<"$OUT"; } && ok "the reserved .invalid host counts as unset: red" || bad ".invalid host: red (rc=$RC)"
mkroot $SIX; sed -i 's/^STORY_DAEMON_HOST=.*/STORY_DAEMON_HOST="host.test"/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q STORY_DAEMON_HOST <<<"$OUT"; } && ok "the reserved .test host counts as unset: red" || bad ".test host: red (rc=$RC)"
mkroot $SIX; sed -i 's|^OTA_URL=.*|OTA_URL="http://story.example/x"|' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q OTA_URL <<<"$OUT"; } && ok "an .example host inside a URL counts as unset: red" || bad ".example host in a URL: red (rc=$RC)"
mkroot $SIX; sed -i 's|^OTA_URL=.*|OTA_URL="http://story.example:8093/x"|' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q OTA_URL <<<"$OUT"; } && ok "an .example host with a port counts as unset: red" || bad ".example host with a port: red (rc=$RC)"
mkroot $SIX; sed -i 's|^STORY_DAEMON_HOST=.*|STORY_DAEMON_HOST="example.com"|' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q STORY_DAEMON_HOST <<<"$OUT"; } && ok "example.com is a reserved placeholder host: red" || bad "example.com: red (rc=$RC)"
for h in example.net example.org host.example.com x.example.org example.com. "http://example.com:8093/x" HOST.EXAMPLE.NET h.test. h.invalid.; do
  mkroot $SIX; sed -i "s|^STORY_DAEMON_HOST=.*|STORY_DAEMON_HOST=\"$h\"|" "$work/r/.cargo/config.toml"; run
  { [ $RC -eq 1 ] && grep -q STORY_DAEMON_HOST <<<"$OUT"; } && ok "placeholder host $h counts as unset: red" || bad "placeholder host $h: red (rc=$RC)"
done
for h in myexample.com example.com.lan example.comx notexample.org example.network host.examples.lan example.de; do
  mkroot $SIX; sed -i "s|^STORY_DAEMON_HOST=.*|STORY_DAEMON_HOST=\"$h\"|" "$work/r/.cargo/config.toml"; run
  [ $RC -eq 0 ] && ok "host $h is a real value: green" || bad "host $h: green (rc=$RC)"
done
mkroot $SIX; sed -i '/^SCRY_HOST=/d' "$work/r/.cargo/config.toml"; sed -i '/^\[env\]/a SCRY_HOST.value = "VAL_dv"' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "NAME.value inside [env] is set: green" || bad "NAME.value in [env]: green (rc=$RC)"
mkroot $SIX; sed -i "s/^SCRY_HOST=.*/SCRY_HOST='VAL_lit'/" "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a single-quoted literal value is set: green" || bad "single-quoted value: green (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST = { force = true }/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT"; } && ok "an inline table with no value key is not set: red" || bad "inline table without value: red (rc=$RC)"
mkroot $SIX; run MQTT_BROKER=192.0.2.1:1883
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "a process example value beats a real config value (Cargo keeps the process value): red" || bad "process example over config: red (rc=$RC)"
mkroot $SIX; run MQTT_BROKER=198.51.100.7:1883
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT" && ! grep -q 198.51.100 <<<"$OUT"; } && ok "the process example is named, its value never printed: red" || bad "process example named, not printed (rc=$RC)"
mkroot $SIX; run MQTT_BROKER=mqtt.example.org
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "a process placeholder host beats a real config value: red" || bad "process placeholder host: red (rc=$RC)"
mkroot SCRY_HOST; sed -i 's|^SCRY_HOST=.*|SCRY_HOST="192.0.2.5:7787"|' "$work/r/.cargo/config.toml"; run OTA_URL=x MQTT_BROKER=x STT_BRIDGE_IP=x STORY_DAEMON_HOST=x STORY_DAEMON_IP=x SCRY_HOST=real-host.lan
[ $RC -eq 0 ] && ok "a real process value beats an example config value: green" || bad "real process over example config: green (rc=$RC)"
mkroot $SIX; run MQTT_BROKER=
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "a set-but-empty process value is used as empty (Cargo does): unset, red" || bad "empty process value: red (rc=$RC)"
mkroot OTA_URL SCRY_HOST MQTT_BROKER STT_BRIDGE_IP STORY_DAEMON_IP; run STORY_DAEMON_HOST=story.example
{ [ $RC -eq 1 ] && grep -q STORY_DAEMON_HOST <<<"$OUT"; } && ok "an example value in the process env counts as unset: red" || bad "example value in env: red (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST="198.18.0.9:7787"/' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a value near the documentation ranges (198.18/15) is a real value: green" || bad "198.18 value: green (rc=$RC)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST="192.0.20.9:7787"/' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "192.0.20.x is not the 192.0.2 range: green" || bad "192.0.20.x: green (rc=$RC)"
# Cargo's other spellings of an [env] entry
mkroot $SIX; sed -i '/^SCRY_HOST=/d' "$work/r/.cargo/config.toml"; sed -i '1i env.SCRY_HOST = "VAL_dotted"' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a dotted env.NAME key at the top is set: green" || bad "dotted env.NAME key: green (rc=$RC)"
mkroot $SIX; sed -i '/^SCRY_HOST=/d' "$work/r/.cargo/config.toml"; printf '[env.SCRY_HOST]\nvalue = "VAL_sub"\nforce = true\n' >>"$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "an [env.NAME] sub-table with a value is set: green" || bad "[env.NAME] sub-table: green (rc=$RC)"
mkroot $SIX; sed -i '/^SCRY_HOST=/d' "$work/r/.cargo/config.toml"; printf '[env.SCRY_HOST]\nvalue = ""\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT"; } && ok "an [env.NAME] sub-table with an empty value is not set: red" || bad "empty [env.NAME] sub-table: red (rc=$RC)"
mkroot $SIX; sed -i '/^SCRY_HOST=/d' "$work/r/.cargo/config.toml"; printf '[env.SCRY_HOST]\nvalue = "192.0.2.4:1"\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT"; } && ok "an [env.NAME] sub-table with an example value is not set: red" || bad "example [env.NAME] sub-table: red (rc=$RC)"
mkroot $SIX; sed -i '/^SCRY_HOST=/d' "$work/r/.cargo/config.toml"; printf '[build]\nenv.SCRY_HOST = "VAL_x"\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT"; } && ok "env.NAME under another table is not an [env] entry: red" || bad "env.NAME under [build]: red (rc=$RC)"
rm -rf "$work/r"; run
[ $RC -eq 2 ] && ok "no config file: exit 2" || bad "no config file: exit 2 (rc=$RC)"
# build.rs: compile its lan_env_warnings function with plain rustc and run it (the firmware build is not needed)
RUSTC=$(command -v rustc || echo "$HOME/.cargo/bin/rustc")
{ printf 'mod build_addr {\n'; grep -vE '^(//!|#!\[)' crates/build-addr/src/lib.rs; printf '}\n'
  sed -n '/^\/\/\/ One `cargo:warning=`/,$p' build.rs; printf 'fn main() { lan_env_warnings(); }\n'; } >"$work/bs.rs"
bsrun() { OUT=$(env -i PATH="$PATH" "$@" "$work/bs" 2>&1); }
if "$RUSTC" --edition 2024 -A warnings -o "$work/bs" "$work/bs.rs" >"$work/bs.out" 2>&1; then
  bsrun
  for v in $SIX; do
    if grep -qx "cargo:rerun-if-env-changed=$v" <<<"$OUT"; then ok "build.rs prints rerun-if-env-changed for $v"; else bad "build.rs prints rerun-if-env-changed for $v"; fi
  done
  [ "$(grep -c '^cargo:rerun-if-env-changed=' <<<"$OUT")" -eq 6 ] && ok "build.rs prints exactly six rerun lines" || bad "build.rs prints exactly six rerun lines"
  [ "$(grep -c '^cargo:warning=' <<<"$OUT")" -eq 6 ] && ok "build.rs warns for all six when none is set" || bad "build.rs warns for all six when none is set"
  bsrun SCRY_HOST=VAL_SECRET OTA_URL=VAL_SECRET MQTT_BROKER=VAL_SECRET STT_BRIDGE_IP=VAL_SECRET STORY_DAEMON_HOST=VAL_SECRET STORY_DAEMON_IP=VAL_SECRET
  { [ "$(grep -c '^cargo:warning=' <<<"$OUT")" -eq 0 ] && ! grep -q VAL_SECRET <<<"$OUT"; } && ok "build.rs: all set, no warning, no value echoed" || bad "build.rs: all set, no warning"
  bsrun SCRY_HOST=192.0.2.10:7787
  grep -q '^cargo:warning=SCRY_HOST ' <<<"$OUT" && ok "build.rs warns when a variable holds a documentation address" || bad "build.rs warns on a documentation address"
else
  bad "build.rs function does not compile: $(head -3 "$work/bs.out" | tr '\n' ' ')"
fi
# wiring: the check is only worth anything if the gate calls it, CI opts out by name, and the build warns.
grep -q 'tools/lan-env-check.sh' tools/preflight.sh && ok "preflight.sh calls the check" || bad "preflight.sh calls the check"
grep -qE '^  LAN_ADDR_EXAMPLES_OK: "1"' .github/workflows/preflight.yml && ok "CI sets the switch for every job (workflow-level env)" || bad "CI sets the switch for every job"
grep -q 'unset_warnings' build.rs && ok "build.rs emits the warnings" || bad "build.rs emits the warnings"
{ grep -q 'LAN_ADDR_EXAMPLES_OK' README.md && grep -q 'LAN_ADDR_EXAMPLES_OK' .cargo/config.example.toml; } && ok "the docs name the switch" || bad "the docs name the switch"
for v in $SIX; do
  if grep -q "\"$v\"" crates/build-addr/src/lib.rs && grep -rq "option_env!(\"$v\")" src; then ok "$v: in LAN_VARS and read by option_env!"; else bad "$v: in LAN_VARS and read by option_env!"; fi
done
# ---- Cargo's precedence: [env] force = true makes the config win, even over an empty process value
cfgset() {  # cfgset <NAME> <toml-line(s)>: replace NAME's line in the config
  sed -i "/^$1=/d;/^$1\./d" "$work/r/.cargo/config.toml"; printf '%s\n' "$2" >>"$work/r/.cargo/config.toml"
}
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "real-broker.lan", force = true }'; run MQTT_BROKER=192.0.2.9
[ $RC -eq 0 ] && ok "force = true: the config decides, an example process value is ignored: green" || bad "force over example process value: green (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "real-broker.lan", force = true }'; run MQTT_BROKER=
[ $RC -eq 0 ] && ok "force = true: the config decides, an empty process value is ignored: green" || bad "force over empty process value: green (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "192.0.2.9", force = true }'; run MQTT_BROKER=real-broker.lan
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "force = true with an example config value: unset even when the process value is real: red" || bad "force with example config value: red (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "", force = true }'; run MQTT_BROKER=real-broker.lan
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "force = true with an empty config value: unset: red" || bad "force with empty config value: red (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "real-broker.lan", force = false }'; run MQTT_BROKER=192.0.2.9
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "force = false: the process value wins, an example there is unset: red" || bad "force=false over example process value: red (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "real-broker.lan", force = false }'; run MQTT_BROKER=
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "force = false: an empty process value is used as empty: red" || bad "force=false over empty process value: red (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "real-broker.lan", force = false }'; run MQTT_BROKER=other-broker.lan
[ $RC -eq 0 ] && ok "force = false: a real process value: green" || bad "force=false with real process value: green (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "real-broker.lan", force = true } # forced'; run MQTT_BROKER=192.0.2.9
[ $RC -eq 0 ] && ok "force = true followed by a comment is still force: green" || bad "force with trailing comment: green (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER $'[env.MQTT_BROKER]\nvalue = "real-broker.lan"\nforce = true'; run MQTT_BROKER=192.0.2.9
[ $RC -eq 0 ] && ok "[env.NAME] with force = true: the config decides: green" || bad "sub-table force: green (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER $'[env.MQTT_BROKER]\nforce = true\nvalue = "real-broker.lan"'; run MQTT_BROKER=
[ $RC -eq 0 ] && ok "[env.NAME] with force before value: the config decides: green" || bad "sub-table force first: green (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER $'MQTT_BROKER.value = "real-broker.lan"\nMQTT_BROKER.force = true'; run MQTT_BROKER=192.0.2.9
[ $RC -eq 0 ] && ok "NAME.value with NAME.force = true: the config decides: green" || bad "dotted force: green (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "real-broker.lan", force = truex }'; run MQTT_BROKER=192.0.2.9
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "force = truex is not force: red" || bad "force = truex: red (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER $'[env.MQTT_BROKER]\nvalue = "real-broker.lan"\nforce = false'; run MQTT_BROKER=192.0.2.9
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "[env.NAME] force = false: the process value wins: red" || bad "sub-table force=false: red (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER $'MQTT_BROKER.value = "real-broker.lan"\nMQTT_BROKER.force = false'; run MQTT_BROKER=192.0.2.9
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "NAME.force = false: the process value wins: red" || bad "dotted force=false: red (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "real-broker.lan, force = true, x" }'; run MQTT_BROKER=192.0.2.9
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "force = true written inside the value string is not force: red" || bad "decoy force in a string: red (rc=$RC)"
mkroot $SIX; sed -i '/^MQTT_BROKER=/d' "$work/r/.cargo/config.toml"; { printf 'env.MQTT_BROKER.value = "real-broker.lan"\nenv.MQTT_BROKER.force = true\n'; cat "$work/r/.cargo/config.toml"; } >"$work/r/c.new" && mv "$work/r/c.new" "$work/r/.cargo/config.toml"; run MQTT_BROKER=192.0.2.9
[ $RC -eq 0 ] && ok "top-level env.NAME.value with env.NAME.force = true: green" || bad "top-level dotted force: green (rc=$RC)"
mkroot $SIX; cfgset MQTT_BROKER 'MQTT_BROKER = { value = "real-broker.lan", force = "true" }'; run MQTT_BROKER=192.0.2.9
{ [ $RC -eq 1 ] && grep -q MQTT_BROKER <<<"$OUT"; } && ok "force = \"true\" (a string) is not force: the process value wins: red" || bad "string force: red (rc=$RC)"
mkroot $SIX; run MQTT_BROKER=real-broker.lan
[ $RC -eq 0 ] && ok "no force, real process value: green" || bad "no force real process value: green (rc=$RC)"

# ---- the other config layers Cargo reads (a parent directory's .cargo/config.toml, then $CARGO_HOME's)
layer() {  # layer <dir> <file-name> <body>
  mkdir -p "$1/.cargo"; printf '%s\n' "$3" >"$1/.cargo/$2"
}
mkroot $SIX; layer "$work" config.toml $'[env]\nOTA_URL = "http://elsewhere.lan/x"'; run
{ [ $RC -eq 1 ] && grep -q OTA_URL <<<"$OUT" && grep -qi "parent or home" <<<"$OUT" && ! grep -q elsewhere <<<"$OUT"; } && ok "a parent directory's cargo config defining a LAN name: refused, name only" || bad "parent layer: refused (rc=$RC)"
rm -rf "$work/.cargo"
mkroot $SIX; layer "$work" config $'[env]\nSCRY_HOST = "x"'; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT"; } && ok "a parent directory's legacy .cargo/config is read too: refused" || bad "legacy parent layer: refused (rc=$RC)"
rm -rf "$work/.cargo"
mkroot $SIX; layer "$work" config.toml $'[env]\nESP_LOG = "debug"'; run
[ $RC -eq 0 ] && ok "a parent layer that sets only an unrelated variable: green" || bad "unrelated parent layer: green (rc=$RC)"
rm -rf "$work/.cargo"
mkroot $SIX; layer "$work" config.toml $'[build]\ntarget = "x"'; run
[ $RC -eq 0 ] && ok "a parent layer with no [env]: green" || bad "parent layer without env: green (rc=$RC)"
rm -rf "$work/.cargo"
mkroot $SIX; mkdir -p "$work/home"; layer "$work/home" config.toml $'[env]\nSTT_BRIDGE_IP = "x"'; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
{ [ $RC -eq 1 ] && grep -q STT_BRIDGE_IP <<<"$OUT"; } && ok "the home cargo config defining a LAN name: refused" || bad "home layer: refused (rc=$RC)"
mkroot $SIX; layer "$work/home" config.toml $'[env]\nESP_LOG = "x"'; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
[ $RC -eq 0 ] && ok "the home cargo config with an unrelated [env]: green" || bad "unrelated home layer: green (rc=$RC)"
rm -rf "$work/home"
mkroot; layer "$work" config.toml $'[env]\nOTA_URL = "x"'; run
{ [ $RC -eq 1 ] && grep -q "parent or home" <<<"$OUT"; } && ok "with nothing set the layer is still named" || bad "layer named when nothing set (rc=$RC)"
# ---- r6: physical path, include, unreadable [env] lines, the legacy file in CARGO_HOME
rm -rf "$work/.cargo"
# a repo reached through a symlink still has the configs above its REAL location
rm -rf "$work/real" "$work/link"; mkdir -p "$work/real/r/.cargo"
{ echo '[env]'; for v in $SIX; do echo "$v=\"VAL_$v\""; done; } >"$work/real/r/.cargo/config.toml"
mkdir -p "$work/real/.cargo"; printf '[env]\nOTA_URL = "x"\n' >"$work/real/.cargo/config.toml"
ln -s "$work/real/r" "$work/link"
OUT=$(env -i HOME="$HOME" PATH="$PATH" LAN_ENV_ROOT="$work/link" LAN_ENV_CARGO_HOME="$work/nohome" "$CHECK" 2>&1); RC=$?
{ [ $RC -eq 1 ] && grep -q OTA_URL <<<"$OUT" && grep -qi "parent or home" <<<"$OUT"; } && ok "a repo reached through a symlink: the config above its real path is found" || bad "symlinked repo: parent layer (rc=$RC)"
rm -f "$work/real/.cargo/config.toml"
OUT=$(env -i HOME="$HOME" PATH="$PATH" LAN_ENV_ROOT="$work/link" LAN_ENV_CARGO_HOME="$work/nohome" "$CHECK" 2>&1); RC=$?
[ $RC -eq 0 ] && ok "the same symlinked repo with nothing above it: green" || bad "symlinked repo, no layer: green (rc=$RC)"
rm -rf "$work/real" "$work/link"
# include is not followed: refused, naming the key
mkroot $SIX; printf 'include = "extra.toml"\n%s' "$(cat "$work/r/.cargo/config.toml")" >"$work/r/.cargo/c.new" && mv "$work/r/.cargo/c.new" "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "include" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "an include key: refused, named, its target not echoed" || bad "include key: refused (rc=$RC)"
mkroot $SIX; printf 'include = [{ path = "extra.toml", optional = true }]\n%s' "$(cat "$work/r/.cargo/config.toml")" >"$work/r/.cargo/c.new" && mv "$work/r/.cargo/c.new" "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "include" <<<"$OUT"; } && ok "an include array: refused" || bad "include array: refused (rc=$RC)"
mkroot $SIX; printf '[build]\ninclude = "x"\n' >>"$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a key called include in another table is not the include key: green" || bad "include in another table: green (rc=$RC)"
# an [env] line the parser cannot read: refused, naming the line number, never the value
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/"SCRY_HOST" = "VAL_Q"/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "line 4" <<<"$OUT" && ! grep -q VAL_Q <<<"$OUT"; } && ok "a quoted key under [env]: refused, line number only" || bad "quoted key: refused (rc=$RC: $OUT)"
mkroot $SIX; printf '[env."MQTT_BROKER"]\nvalue = "VAL_Q"\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "line 9" <<<"$OUT" && ! grep -q VAL_Q <<<"$OUT"; } && ok "[env.\"NAME\"]: refused, line number only" || bad "quoted sub-table: refused (rc=$RC: $OUT)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST = {\n  value = "VAL_Q",\n  force = true\n}/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "line 4" <<<"$OUT" && ! grep -q VAL_Q <<<"$OUT"; } && ok "a multi-line inline table under [env]: refused, line number only" || bad "multi-line table: refused (rc=$RC: $OUT)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST = """VAL_Q"""/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "line 4" <<<"$OUT"; } && ok "a triple-quoted value under [env]: refused" || bad "triple-quoted value: refused (rc=$RC)"
mkroot $SIX; printf '[env.OTA_URL]\nvalue = "VAL_Q"\nodd line here\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "line 11" <<<"$OUT"; } && ok "a stray line in an [env.NAME] table: refused" || bad "stray sub-table line: refused (rc=$RC: $OUT)"
mkroot $SIX; printf '\n[env.SCRY_HOST]\nvalue = "VAL_ok"\nforce = true\nrelative = false\n' >>"$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "negative control: every parsed spelling in one [env] still passes" || bad "parsed spellings: green (rc=$RC: $OUT)"
mkroot $SIX; sed -i 's/^SCRY_HOST=.*/SCRY_HOST = { value = "VAL_ok", force = true } # note/;s/^OTA_URL=.*/OTA_URL.value = "VAL_ok"/;s/^MQTT_BROKER=.*/MQTT_BROKER = '"'"'VAL_ok'"'"'/' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "negative control: inline table with a comment, dotted value, literal string: green" || bad "ordinary spellings: green (rc=$RC: $OUT)"
mkroot $SIX; printf 'SCRY_HOST.other = "VAL_Q"\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "line 9" <<<"$OUT" && ! grep -q VAL_Q <<<"$OUT"; } && ok "an unknown dotted key under [env]: refused" || bad "unknown dotted key: refused (rc=$RC: $OUT)"
mkroot $SIX; printf '[env.OTA_URL]\nvalue = "VAL_ok"\nfoo = "VAL_Q"\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "line 11" <<<"$OUT" && ! grep -q VAL_Q <<<"$OUT"; } && ok "an unknown key in an [env.NAME] table: refused" || bad "unknown sub-table key: refused (rc=$RC: $OUT)"
mkroot $SIX; printf 'env = { SCRY_HOST = "VAL_Q" }\n' | cat - "$work/r/.cargo/config.toml" >"$work/r/c.new" && mv "$work/r/c.new" "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "line 1" <<<"$OUT" && ! grep -q VAL_Q <<<"$OUT"; } && ok "a top-level env = { ... } table: refused" || bad "top-level env table: refused (rc=$RC: $OUT)"
# the same unreadable-line refusal for a layer that could be hiding a name
mkroot $SIX; layer "$work" config.toml $'[env]\n"MQTT_BROKER" = "x"'; run
{ [ $RC -eq 1 ] && grep -q "line 2" <<<"$OUT" && grep -qi "parent or home" <<<"$OUT"; } && ok "an unreadable [env] line in a parent layer: refused" || bad "unreadable layer line: refused (rc=$RC: $OUT)"
rm -rf "$work/.cargo"
# the legacy file (no .toml) inside CARGO_HOME
mkroot $SIX; mkdir -p "$work/home"; layer "$work/home" config $'[env]\nSTORY_DAEMON_IP = "x"'; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
{ [ $RC -eq 1 ] && grep -q STORY_DAEMON_IP <<<"$OUT"; } && ok "the legacy config file in CARGO_HOME defining a LAN name: refused" || bad "legacy home layer: refused (rc=$RC)"
rm -rf "$work/home"
# ---- #153: [[include]] tables, the include message for a layer, CRLF, an unreadable layer file
mkroot $SIX; printf '[[include]]\npath = "extra.toml"\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "has an include key" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "[[include]] in the repo config: refused, named, target not echoed" || bad "[[include]] repo: refused (rc=$RC: $OUT)"
mkroot $SIX; printf '[include]\npath = "extra.toml"\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "has an include key" <<<"$OUT"; } && ok "[include] (one bracket) in the repo config: refused" || bad "[include] repo: refused (rc=$RC: $OUT)"
mkroot $SIX; mkdir -p "$work/home"; layer "$work/home" config.toml $'[[include]]\npath = "extra.toml"'; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
{ [ $RC -eq 1 ] && grep -q "has an include" <<<"$OUT" && grep -qi "parent or home" <<<"$OUT" && ! grep -q "line include" <<<"$OUT"; } && ok "[[include]] in the home layer: refused, and the message names the include" || bad "[[include]] home layer: refused (rc=$RC: $OUT)"
rm -rf "$work/home"
mkroot $SIX; layer "$work" config.toml $'include = "extra.toml"\n[env]\nESP_LOG = "x"'; run
{ [ $RC -eq 1 ] && grep -q "has an include" <<<"$OUT" && ! grep -q "line include" <<<"$OUT"; } && ok "an include key in a parent layer: the message names the include, not 'line include'" || bad "include key parent layer message (rc=$RC: $OUT)"
rm -rf "$work/.cargo"
mkroot $SIX; layer "$work" config.toml $'[build]\nx = "include"'; run
[ $RC -eq 0 ] && ok "the word include as a value in a layer is not an include: green" || bad "include as a value: green (rc=$RC: $OUT)"
rm -rf "$work/.cargo"
# CRLF line endings are read like LF ones
mkroot $SIX; sed -i 's/$/\r/' "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a CRLF repo config with all six set: green" || bad "CRLF repo config: green (rc=$RC: $OUT)"
mkroot $SIX; sed -i 's/$/\r/' "$work/r/.cargo/config.toml"; sed -i 's/^SCRY_HOST=.*/SCRY_HOST="192.0.2.5"\r/' "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q SCRY_HOST <<<"$OUT"; } && ok "a CRLF config with an example value: still red" || bad "CRLF example value: red (rc=$RC: $OUT)"
mkroot $SIX; layer "$work" config.toml $'[env]\r\nOTA_URL = "x"\r'; run
{ [ $RC -eq 1 ] && grep -q OTA_URL <<<"$OUT" && grep -qi "parent or home" <<<"$OUT"; } && ok "a CRLF parent layer defining a LAN name: refused" || bad "CRLF layer: refused (rc=$RC: $OUT)"
rm -rf "$work/.cargo"
# a layer file that exists but cannot be read: refused
if [ "$(id -u)" = 0 ]; then ok "unreadable layer file: skipped as root (root reads mode 000)"; else
  mkroot $SIX; layer "$work" config.toml $'[env]\nESP_LOG = "x"'; chmod 000 "$work/.cargo/config.toml"; run
  { [ $RC -eq 1 ] && grep -qi "cannot be read" <<<"$OUT" && grep -qi "parent or home" <<<"$OUT"; } && ok "a parent layer file that cannot be read: refused" || bad "unreadable layer: refused (rc=$RC: $OUT)"
  chmod 600 "$work/.cargo/config.toml"; rm -rf "$work/.cargo"
fi
# ---- #155 r2: quoted include headers, a byte-order mark, the CR of the value parser
for hdr in '[["include"]]' "[['include']]"; do
  mkroot $SIX; printf '%s\npath = "extra.toml"\n' "$hdr" >>"$work/r/.cargo/config.toml"; run
  { [ $RC -eq 1 ] && grep -q "has an include key" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "the quoted header $hdr in the repo config: refused" || bad "quoted include header $hdr, repo: refused (rc=$RC: $OUT)"
done
mkroot $SIX; mkdir -p "$work/home"; layer "$work/home" config.toml $'[["include"]]\npath = "extra.toml"'; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
{ [ $RC -eq 1 ] && grep -q "has an include" <<<"$OUT" && grep -qi "parent or home" <<<"$OUT"; } && ok "a quoted [[\"include\"]] in the home layer: refused" || bad "quoted include header, home layer: refused (rc=$RC: $OUT)"
rm -rf "$work/home"
mkroot $SIX; printf '[["other"]]\nx = 1\n' >>"$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a quoted header that is not include is not an include: green" || bad "quoted other header: green (rc=$RC: $OUT)"
BOM=$(printf '\357\273\277')
mkroot $SIX; { printf '%s%s\n' "$BOM" 'include = "extra.toml"'; cat "$work/r/.cargo/config.toml"; } >"$work/r/c.new" && mv "$work/r/c.new" "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "has an include key" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "a byte-order mark before an include key in the repo config: refused" || bad "BOM before include key, repo: refused (rc=$RC: $OUT)"
mkroot $SIX; { printf '%s%s\n' "$BOM" '[[include]]'; printf 'path = "extra.toml"\n'; cat "$work/r/.cargo/config.toml"; } >"$work/r/c.new" && mv "$work/r/c.new" "$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "has an include key" <<<"$OUT"; } && ok "a byte-order mark before [[include]] in the repo config: refused" || bad "BOM before [[include]], repo: refused (rc=$RC: $OUT)"
mkroot $SIX; { printf '%s%s\n' "$BOM" '[env]'; tail -n +2 "$work/r/.cargo/config.toml"; } >"$work/r/c.new" && mv "$work/r/c.new" "$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a byte-order mark before [env] with all six set: green (the value parser reads it)" || bad "BOM before [env]: green (rc=$RC: $OUT)"
mkroot $SIX; mkdir -p "$work/home"; mkdir -p "$work/home/.cargo"; { printf '%s%s\n' "$BOM" 'include = "extra.toml"'; printf '[env]\nESP_LOG = "x"\n'; } >"$work/home/.cargo/config.toml"; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
{ [ $RC -eq 1 ] && grep -q "has an include" <<<"$OUT" && grep -qi "parent or home" <<<"$OUT"; } && ok "a byte-order mark before an include key in the home layer: refused" || bad "BOM before include key, home layer: refused (rc=$RC: $OUT)"
rm -rf "$work/home"
# CRLF, example value + force = true while the process holds a real value: the config decides, so it is unset
mkroot $SIX; sed -i '/^OTA_URL=/d' "$work/r/.cargo/config.toml"; printf 'OTA_URL.value = "192.0.2.5"\nOTA_URL.force = true\n' >>"$work/r/.cargo/config.toml"
sed -i 's/$/\r/' "$work/r/.cargo/config.toml"; run OTA_URL=real-value
{ [ $RC -eq 1 ] && grep -q "unset: OTA_URL" <<<"$OUT"; } && ok "a CRLF config with an example value and force = true beats a real process value: unset" || bad "CRLF force row: unset (rc=$RC: $OUT)"
# ---- #155 r3: a backslash (a \u escape) in a quoted key or table name is refused, undecoded
for esc in '[["\u0069nclude"]]' '[["incl\u0075de"]]' '["\u0065nv"]'; do
  mkroot $SIX; printf '%s\npath = "extra.toml"\n' "$esc" >>"$work/r/.cargo/config.toml"; run
  { [ $RC -eq 1 ] && grep -q "backslash" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "the escaped header $esc in the repo config: refused" || bad "escaped header $esc, repo: refused (rc=$RC: $OUT)"
done
for key in '"\u0069nclude"' '"incl\u0075de"'; do
  mkroot $SIX; { printf '%s = [{ path = "extra.toml" }]\n' "$key"; cat "$work/r/.cargo/config.toml"; } >"$work/r/c.new" && mv "$work/r/c.new" "$work/r/.cargo/config.toml"; run
  { [ $RC -eq 1 ] && grep -q "backslash" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "the escaped top-level key $key in the repo config: refused" || bad "escaped key $key, repo: refused (rc=$RC: $OUT)"
done
mkroot $SIX; mkdir -p "$work/home"; layer "$work/home" config.toml $'"\\u0069nclude" = ["extra.toml"]\n[env]\nESP_LOG = "x"'; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
{ [ $RC -eq 1 ] && grep -qi "parent or home" <<<"$OUT" && grep -q "line 1" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "an escaped include key in the home layer: refused, by line number" || bad "escaped key, home layer: refused (rc=$RC: $OUT)"
rm -rf "$work/home"
mkroot $SIX; mkdir -p "$work/home"; layer "$work/home" config.toml $'[["incl\\u0075de"]]\npath = "extra.toml"'; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
{ [ $RC -eq 1 ] && grep -qi "parent or home" <<<"$OUT" && grep -q "line 1" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "an escaped include header in the home layer: refused, by line number" || bad "escaped header, home layer: refused (rc=$RC: $OUT)"
rm -rf "$work/home"
# negative controls: a backslash in a VALUE, or in a comment, is not a key
mkroot $SIX; sed -i 's/^ESP_LOG=.*/ESP_LOG="C:\\temp\\x"/' "$work/r/.cargo/config.toml"; printf 'note = "a\\b"\n[build]\nx = "q\\u0069"\n' >>"$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a backslash inside a value is not a key: green" || bad "backslash in a value: green (rc=$RC: $OUT)"
mkroot $SIX; printf '[build] # C:\\dir\n' >>"$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a backslash in a header comment is not in the name: green" || bad "backslash in a header comment: green (rc=$RC: $OUT)"
# the byte-order mark under a UTF-8 locale (the check runs its awks under LC_ALL=C; mawk is byte-based, so this row cannot tell
# that setting apart on mawk: it pins the behaviour for an awk that is not)
mkroot $SIX; { printf '%s%s\n' "$BOM" 'include = "extra.toml"'; cat "$work/r/.cargo/config.toml"; } >"$work/r/c.new" && mv "$work/r/c.new" "$work/r/.cargo/config.toml"; run LC_ALL=C.UTF-8
{ [ $RC -eq 1 ] && grep -q "has an include key" <<<"$OUT"; } && ok "a byte-order mark before an include key under a UTF-8 locale: refused" || bad "BOM under a UTF-8 locale: refused (rc=$RC: $OUT)"
# ---- #155 r4: a line inside a multi-line value is part of the value, never a table header or a key
prepend() {  # prepend <text>: put top-level lines before the [env] table of the repo config
  { printf '%b' "$1"; cat "$work/r/.cargo/config.toml"; } >"$work/r/c.new" && mv "$work/r/c.new" "$work/r/.cargo/config.toml"
}
for form in 'array|x = [\n[1],\n]\n' 'triple double quote|x = """\n[build]\n"""\n' "triple single quote|x = '''\n[build]\n'''\n"; do
  name=${form%%|*}; text=${form#*|}
  mkroot $SIX; prepend "$text"'include = ["extra.toml"]\n'; run
  { [ $RC -eq 1 ] && grep -q "has an include" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "an include after a multi-line $name value is not hidden: refused" || bad "multi-line $name hides include, repo: refused (rc=$RC: $OUT)"
  mkroot $SIX; mkdir -p "$work/home"; layer "$work/home" config.toml "$(printf '%b' "$text"'include = ["extra.toml"]\n')"; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
  { [ $RC -eq 1 ] && grep -qi "parent or home" <<<"$OUT" && grep -q "has an include" <<<"$OUT"; } && ok "an include after a multi-line $name value in a home layer: refused" || bad "multi-line $name hides include, home layer: refused (rc=$RC: $OUT)"
  rm -rf "$work/home"
  mkroot $SIX; mkdir -p "$work/home"; layer "$work/home" config.toml "$(printf '%b' "$text"'env.OTA_URL = "VAL_hidden"\n')"; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
  { [ $RC -eq 1 ] && grep -q "defined in a parent or home" <<<"$OUT" && grep -q OTA_URL <<<"$OUT" && ! grep -q VAL_hidden <<<"$OUT"; } && ok "an env.NAME after a multi-line $name value in a home layer: refused, name only" || bad "multi-line $name hides env.X, home layer: refused (rc=$RC: $OUT)"
  rm -rf "$work/home"
done
# a quote character inside a triple-quoted string does not end it
mkroot $SIX; prepend 'x = """\nsaid "hi" and left\n[build]\n"""\ninclude = ["extra.toml"]\n'; run
{ [ $RC -eq 1 ] && grep -q "has an include" <<<"$OUT" && ! grep -q extra.toml <<<"$OUT"; } && ok "a quote inside a multi-line string does not end it: the include after it is refused" || bad "quote inside a multi-line string: refused (rc=$RC: $OUT)"
# the parser reads the same way: an [env] line INSIDE a string is not a setting
mkroot SCRY_HOST MQTT_BROKER STT_BRIDGE_IP STORY_DAEMON_HOST STORY_DAEMON_IP; printf '[other]\nnote = """\n[env]\nOTA_URL = "VAL_fake"\n"""\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "unset:.*OTA_URL" <<<"$OUT"; } && ok "an [env] line inside a multi-line string sets nothing: OTA_URL unset" || bad "[env] inside a string: unset (rc=$RC: $OUT)"
# a multi-line value that is NOT hiding anything stays green
mkroot $SIX; printf '[build]\nrustflags = [\n  "-C", "x",\n  ["y"],\n]\nnote = """\nplain words\n"""\n' >>"$work/r/.cargo/config.toml"; run
[ $RC -eq 0 ] && ok "a multi-line array and string in another table: green" || bad "multi-line values in another table: green (rc=$RC: $OUT)"
mkroot $SIX; prepend 'note = """\ninclude = ["extra.toml"]\n"""\n'; run
[ $RC -eq 0 ] && ok "the word include inside a multi-line string is not an include: green" || bad "include inside a string: green (rc=$RC: $OUT)"
# a multi-line value under [env] is still refused, by its first line only
mkroot $SIX; printf '[env]\nOTA_URL = [\n"a",\n]\n' >>"$work/r/.cargo/config.toml"; run
{ [ $RC -eq 1 ] && grep -q "cannot read line" <<<"$OUT"; } && ok "a multi-line value under [env]: still refused" || bad "multi-line value under [env]: refused (rc=$RC: $OUT)"
# the exit code of a home layer defining a LAN name, in both spellings the header promises 1 for
for body in $'[env]\nOTA_URL = "VAL_h"' 'env.OTA_URL = "VAL_h"'; do
  mkroot $SIX; mkdir -p "$work/home"; layer "$work/home" config.toml "$body"; run LAN_ENV_CARGO_HOME="$work/home/.cargo"
  { [ $RC -eq 1 ] && grep -q "defined in a parent or home" <<<"$OUT" && grep -q OTA_URL <<<"$OUT"; } && ok "a home layer defining a LAN name ($body): exit 1, name only" || bad "home layer ($body): exit 1 (rc=$RC: $OUT)"
  rm -rf "$work/home"
done
rm -rf "$work/.cargo"
mkroot $SIX; run LAN_ADDR_EXAMPLES_OK=1
[ $RC -eq 0 ] && ok "the examples switch still short-circuits" || bad "switch (rc=$RC)"
exit $fail
