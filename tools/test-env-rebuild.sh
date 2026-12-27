#!/usr/bin/env bash
# test-env-rebuild.sh: does cargo rebuild when a value in .cargo/config.toml [env] changes?
#
# The firmware reads every LAN address with option_env!, and the real values live in the gitignored
# .cargo/config.toml [env] table. If cargo did NOT rebuild after that table changed, an edit to SCRY_HOST would
# leave the old address in the next image. This builds a tiny dependency-free crate that reads two variables the
# same two ways the firmware does (option_env! in the source, and a build.rs that prints rerun-if-env-changed),
# changes the config between builds, and checks the output follows. Hermetic: no network, no firmware toolchain.
# Exit 0 all rows pass, 1 a row failed, 2 environment (no cargo).
set -u
CARGO=$(command -v cargo || echo "$HOME/.cargo/bin/cargo")
[ -x "$CARGO" ] || { echo "test-env-rebuild: no cargo" >&2; exit 2; }
base=${TMPDIR:-${XDG_CACHE_HOME:-$HOME/.cache}}; mkdir -p "$base" || exit 2
work=$(mktemp -d "$base/env-rebuild.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
fail=0
ok()  { echo "ok   $1"; }
bad() { echo "FAIL $1"; fail=1; }
mkdir -p "$work/p/src" "$work/p/.cargo"
cat >"$work/p/Cargo.toml" <<'EOF'
[package]
name = "envprobe"
version = "0.1.0"
edition = "2024"
build = "build.rs"
[workspace]
EOF
cat >"$work/p/build.rs" <<'EOF'
fn main() {
    println!("cargo:rerun-if-env-changed=PROBE_A");
}
EOF
cat >"$work/p/src/main.rs" <<'EOF'
fn main() {
    // A is also named by build.rs; B is read ONLY through option_env! (as most firmware variables are).
    println!("A={} B={}", option_env!("PROBE_A").unwrap_or("-"), option_env!("PROBE_B").unwrap_or("-"));
}
EOF
cfg() { printf '[env]\nPROBE_A = "%s"\nPROBE_B = "%s"\n' "$1" "$2" >"$work/p/.cargo/config.toml"; }
build_run() {   # prints the probe's line
  ( cd "$work/p" && env -u PROBE_A -u PROBE_B CARGO_TARGET_DIR="$work/t" ionice -c3 nice -n 15 \
      "$CARGO" run -q --offline 2>/dev/null )
}
cfg one two;  out=$(build_run)
[ "$out" = "A=one B=two" ] && ok "first build reads both values from [env]" || bad "first build reads both values (got '$out')"
cfg one three; out=$(build_run)
[ "$out" = "A=one B=three" ] && ok "a changed value that only option_env! reads is rebuilt" || bad "option_env!-only change is rebuilt (got '$out')"
cfg four three; out=$(build_run)
[ "$out" = "A=four B=three" ] && ok "a changed value named by rerun-if-env-changed is rebuilt" || bad "rerun-if-env-changed change is rebuilt (got '$out')"
cfg four three; : >"$work/p/.cargo/config.toml.touch"; out=$(build_run)
[ "$out" = "A=four B=three" ] && ok "an unchanged config keeps the same output" || bad "unchanged config (got '$out')"
exit $fail
