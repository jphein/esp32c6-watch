#!/usr/bin/env bash
# test-hosts-env.sh: rows for tools/hosts-env.sh (the one place a tool reads a host name from) and for the tools that
# refuse to run without one. Exit 0 all rows pass, 1 a row failed, 2 environment.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
base=${TMPDIR:-${XDG_CACHE_HOME:-$HOME/.cache}}; mkdir -p "$base" || exit 2
work=$(mktemp -d "$base/hosts-env-test.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
fail=0
ok()  { echo "ok   $1"; }
bad() { echo "FAIL $1"; fail=1; }
# probe <env-assignments...>: source hosts-env.sh with WATCH_HOSTS_FILE=$work/h, print the four variables
probe() { env -i HOME="$HOME" PATH="$PATH" WATCH_HOSTS_FILE="$work/h" "$@" bash -c '. tools/hosts-env.sh; echo "[$BUILD_HOST|$OTA_SSH_HOST|$OTA_REMOTE_DIR|$BRIDGE_HOST]${OTHER:+ OTHER=$OTHER}"'; }
printf 'BUILD_HOST=b1\nOTA_SSH_HOST=o1\nOTA_REMOTE_DIR=/srv/x\nBRIDGE_HOST=u@h1\n' >"$work/h"
[ "$(probe)" = "[b1|o1|/srv/x|u@h1]" ] && ok "the file fills all four" || bad "file fills all four ($(probe))"
[ "$(probe BUILD_HOST=envb)" = "[envb|o1|/srv/x|u@h1]" ] && ok "a variable already set wins over the file" || bad "env wins ($(probe BUILD_HOST=envb))"
printf '# comment\n\nBUILD_HOST="quoted"\nOTHER=ignored\nPATH=/nowhere\n' >"$work/h"
[ "$(probe)" = "[quoted|||]" ] && ok "comments, blanks and quotes handled; unknown keys ignored (PATH not overridden)" || bad "parse ($(probe))"
rm -f "$work/h"
[ "$(probe)" = "[|||]" ] && ok "no file: all four empty, no error" || bad "no file ($(probe))"
printf 'BUILD_HOST=\n' >"$work/h"
[ "$(probe BUILD_HOST=envb)" = "[envb|||]" ] && ok "an empty file value does not replace an env value" || bad "empty file value"
printf 'BUILD_HOST=b1\n' >"$work/h"
[ "$(probe BUILD_HOST=)" = "[b1|||]" ] && ok "an empty env value is filled from the file" || bad "empty env filled ($(probe BUILD_HOST=))"
# the tools refuse without a host, naming the variable and never defaulting to a machine
run_tool() { env -i HOME="$HOME" PATH="$PATH" WATCH_HOSTS_FILE="$work/none" "$@" 2>&1; }
out=$(run_tool bash tools/watch-bridge/deploy.sh --dry-run); rc=$?
{ [ $rc -eq 22 ] && grep -q BRIDGE_HOST <<<"$out"; } && ok "deploy.sh without BRIDGE_HOST: exit 22 naming it" || bad "deploy.sh needs a host (rc=$rc)"
out=$(run_tool bash tools/build-s3.sh); rc=$?
{ [ $rc -ne 0 ] && grep -q BUILD_HOST <<<"$out"; } && ok "build-s3.sh without BUILD_HOST: refuses naming it" || bad "build-s3.sh needs a host (rc=$rc)"
out=$(run_tool python3 -I tools/watchctl ota-status); rc=$?
{ [ $rc -eq 2 ] && grep -q OTA_SSH_HOST <<<"$out"; } && ok "watchctl ota-status without OTA_SSH_HOST: exit 2 naming it" || bad "watchctl needs a host (rc=$rc)"
out=$(run_tool python3 -I tools/watchctl list); rc=$?
{ [ $rc -eq 0 ] && grep -q SIGIL <<<"$out"; } && ok "watchctl list with no fleet file: an empty table, exit 0" || bad "watchctl list with no fleet (rc=$rc)"
# CRLF in the file: the value must not carry the \r
printf 'BUILD_HOST=b1\r\nOTA_SSH_HOST=o1\r\n' >"$work/h"
[ "$(probe)" = "[b1|o1||]" ] && ok "a CRLF file gives clean values (no carriage return)" || bad "CRLF values ($(probe | od -c | head -2 | tr -d '\n'))"
# a value that starts with '-' would be read by ssh as an option: refused, from the file or the environment
printf 'BUILD_HOST=-oProxyCommand=x\nOTA_SSH_HOST=o1\n' >"$work/h"
[ "$(probe 2>/dev/null)" = "[|o1||]" ] && ok "a file value starting with - is refused (left empty)" || bad "dash value from the file ($(probe 2>/dev/null))"
[ "$(probe BRIDGE_HOST=-x 2>/dev/null)" = "[|o1||]" ] && ok "an environment value starting with - is refused too" || bad "dash value from the environment ($(probe BRIDGE_HOST=-x 2>/dev/null))"
probe BUILD_HOST=-x 2>&1 >/dev/null | grep -q "BUILD_HOST" && ok "the refusal names the variable, not the value" || bad "dash refusal message"
! probe BUILD_HOST=-oSecret 2>&1 | grep -q "oSecret" && ok "the refused value is never printed" || bad "refused value echoed"
printf 'BUILD_HOST=a-b\n' >"$work/h"
[ "$(probe)" = "[a-b|||]" ] && ok "a dash inside a value is fine" || bad "inner dash ($(probe))"

# preflight and ota_push read the same file: a throwaway tree holding copies of the scripts and nothing else
mkcopy() {  # mkcopy <dir>
  rm -rf "$1"; mkdir -p "$1/tools" "$1/crates/build-addr/src" "$1/.cargo"
  cp tools/preflight.sh tools/ota_push.sh tools/hosts-env.sh tools/lan-env-check.sh "$1/tools/"
  cp crates/build-addr/src/lib.rs "$1/crates/build-addr/src/"
  { echo '[env]'; for v in OTA_URL SCRY_HOST MQTT_BROKER STT_BRIDGE_IP STORY_DAEMON_HOST STORY_DAEMON_IP; do echo "$v=\"real-$v.lan\""; done; } >"$1/.cargo/config.toml"
}
stub="$work/stub"; mkdir -p "$stub"
printf '#!/bin/sh\necho "stub-ssh $*" >>"%s/calls"\nexit 0\n' "$work" >"$stub/ssh"; cp "$stub/ssh" "$stub/scp"; cp "$stub/ssh" "$stub/remotebuild"; chmod +x "$stub/ssh" "$stub/scp" "$stub/remotebuild"
penv() { env -i HOME="$HOME" PATH="$stub:$PATH" LAN_ENV_CARGO_HOME="$work/nohome" "$@"; }
mkcopy "$work/pc"; rm -f "$work/h2"
out=$(penv WATCH_HOSTS_FILE="$work/h2" bash "$work/pc/tools/preflight.sh" --builder remotebuild --tests-only 2>&1); rc=$?
{ [ $rc -ne 0 ] && grep -q BUILD_HOST <<<"$out"; } && ok "preflight --builder remotebuild without BUILD_HOST: refuses naming it" || bad "preflight needs BUILD_HOST (rc=$rc)"
printf 'BUILD_HOST=filehost\n' >"$work/h2"; rm -f "$work/calls"
out=$(penv WATCH_HOSTS_FILE="$work/h2" timeout -k 2 20 bash "$work/pc/tools/preflight.sh" --builder remotebuild --tests-only 2>&1); rc=$?
! grep -q "BUILD_HOST" <<<"$out" && ok "preflight reads BUILD_HOST from hosts.local.env (no refusal)" || bad "preflight ignores the hosts file ($out)"
mkcopy "$work/oc"; rm -f "$work/h3"
out=$(penv WATCH_HOSTS_FILE="$work/h3" bash "$work/oc/tools/ota_push.sh" --clear 2>&1); rc=$?
{ [ $rc -ne 0 ] && grep -q OTA_SSH_HOST <<<"$out"; } && ok "ota_push without OTA_SSH_HOST: refuses naming it" || bad "ota_push needs OTA_SSH_HOST (rc=$rc)"
printf 'OTA_SSH_HOST=otahost\nOTA_REMOTE_DIR=/srv/o\n' >"$work/h3"; rm -f "$work/calls"
out=$(penv WATCH_HOSTS_FILE="$work/h3" bash "$work/oc/tools/ota_push.sh" --clear 2>&1); rc=$?
{ [ $rc -eq 0 ] && grep -q "stub-ssh otahost" "$work/calls"; } && ok "ota_push reads OTA_SSH_HOST from hosts.local.env and ssh goes to it" || bad "ota_push ignores the hosts file (rc=$rc: $out)"
exit $fail
