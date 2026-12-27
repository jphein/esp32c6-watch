#!/usr/bin/env bash
# test-buildcfg-const.sh: a malformed LAN address in the build environment fails the BUILD.
#
# The firmware parses SCRY_HOST-style env values with crates/build-addr's `ipv4` in a `const`. A panic in const
# evaluation is a compile error, and this proves it on the host with plain rustc (no firmware toolchain, no
# network): the same library source, one const with a good value (must compile) and one with a bad value
# (must NOT compile, and the error must be the const-panic message). Exit 0 ok, 1 a row failed, 2 environment.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
RUSTC=$(command -v rustc || echo "$HOME/.cargo/bin/rustc")
[ -x "$RUSTC" ] || { echo "test-buildcfg-const: no rustc" >&2; exit 2; }
base=${TMPDIR:-${XDG_CACHE_HOME:-$HOME/.cache}}; mkdir -p "$base" || exit 2
work=$(mktemp -d "$base/buildcfg-const.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
fail=0
try() {   # try <name> <literal> <expect: ok|err>
  local name=$1 lit=$2 expect=$3
  { printf '#![no_std]\n'; grep -vE '^(//!|#!\[)' crates/build-addr/src/lib.rs; printf 'pub const X: [u8; 4] = ipv4("%s");\n' "$lit"; } >"$work/t.rs"
  if "$RUSTC" --edition 2024 --crate-type lib --emit=metadata -o "$work/t.rmeta" "$work/t.rs" >"$work/out" 2>&1; then rc=0; else rc=1; fi
  if [ "$expect" = ok ] && [ $rc -eq 0 ]; then echo "ok   $name"
  elif [ "$expect" = err ] && [ $rc -eq 1 ] && grep -q "bad IPv4 address in the build environment" "$work/out"; then echo "ok   $name"
  else echo "FAIL $name (expected $expect, rc=$rc)"; sed 's/^/     /' "$work/out" | head -6; fail=1; fi
}
try "good address compiles" "192.0.2.11" ok
try "three octets fail the build" "192.0.2" err
try "octet over 255 fails the build" "192.0.2.256" err
try "port suffix fails the build" "192.0.2.11:80" err
try "empty value fails the build" "" err
tryne() {   # tryne <name> <literal> <expect>: the same for build_addr::nonempty
  local name=$1 lit=$2 expect=$3
  { printf '#![no_std]\n'; grep -vE '^(//!|#!\[)' crates/build-addr/src/lib.rs; printf 'pub const X: &str = nonempty("%s");\n' "$lit"; } >"$work/t.rs"
  if "$RUSTC" --edition 2024 --crate-type lib --emit=metadata -o "$work/t.rmeta" "$work/t.rs" >"$work/out" 2>&1; then rc=0; else rc=1; fi
  if [ "$expect" = ok ] && [ $rc -eq 0 ]; then echo "ok   $name"
  elif [ "$expect" = err ] && [ $rc -eq 1 ] && grep -q "empty value in the build environment" "$work/out"; then echo "ok   $name"
  else echo "FAIL $name (expected $expect, rc=$rc)"; sed 's/^/     /' "$work/out" | head -6; fail=1; fi
}
tryne "a non-empty name compiles" "story-daemon.example" ok
tryne "an empty name fails the build" "" err
exit $fail
