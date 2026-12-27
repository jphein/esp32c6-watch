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
exit $fail
