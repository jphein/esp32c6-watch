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
  OUT=$(env -i HOME="$HOME" PATH="$PATH" LAN_ENV_ROOT="$work/r" "$@" "$CHECK" 2>&1); RC=$?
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
rm -rf "$work/r"; run
[ $RC -eq 2 ] && ok "no config file: exit 2" || bad "no config file: exit 2 (rc=$RC)"
# wiring: the check is only worth anything if the gate calls it, CI opts out by name, and the build warns.
grep -q 'tools/lan-env-check.sh' tools/preflight.sh && ok "preflight.sh calls the check" || bad "preflight.sh calls the check"
grep -qE '^  LAN_ADDR_EXAMPLES_OK: "1"' .github/workflows/preflight.yml && ok "CI sets the switch for every job (workflow-level env)" || bad "CI sets the switch for every job"
grep -q 'unset_warnings' build.rs && ok "build.rs emits the warnings" || bad "build.rs emits the warnings"
{ grep -q 'LAN_ADDR_EXAMPLES_OK' README.md && grep -q 'LAN_ADDR_EXAMPLES_OK' .cargo/config.example.toml; } && ok "the docs name the switch" || bad "the docs name the switch"
for v in $SIX; do
  if grep -q "\"$v\"" crates/build-addr/src/lib.rs && grep -rq "option_env!(\"$v\")" src; then ok "$v: in LAN_VARS and read by option_env!"; else bad "$v: in LAN_VARS and read by option_env!"; fi
done
exit $fail
