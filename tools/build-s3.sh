#!/usr/bin/env bash
# build-s3.sh — the S3 (board-esp32s3-cyd) arm's build path. The riscv arms use
# remotebuild directly; the Xtensa arm needs five things remotebuild doesn't do:
#   1. the espup toolchain (+esp) with ~/export-esp.sh sourced (GCC linker
#      xtensa-esp32s3-elf-gcc must be on PATH — an unsourced shell fails with
#      "linker not found", which reads like a broken toolchain);
#   2. CARGO_PROFILE_RELEASE_OPT_LEVEL=2 — the size-optimising levels (s/z)
#      crash the Xtensa LLVM scavenger under fat LTO (smol targets/s3-cyd/
#      PORT-SCOPING.md §6.1); 2 links. NEVER change the shared global profile:
#      every C3/C6/C5 measurement on record depends on it.
#   3. fetching the xtensa ELF back (remotebuild's fetch is hardcoded to the
#      riscv triple; see the stale-artifact hazard note in remotebuild itself).
#   4. -mtext-section-literals. An Xtensa load reaches a constant at most 256 KB
#      back, and by default a function's constants all sit in front of it. The
#      generated UI function `ensure_instantiated` is 254 KB with 8 KB of
#      constants, so its last load fell 376 B short and the link failed
#      ("l32r: literal target out of range", 2027-01-01). The flag puts the
#      constants inside the code. Cost: about 390 KB of flash, 1.8 KB of RAM.
#   5. the esp toolchain 1.98.0 or older. 1.98.1 and 1.100 turn "the low byte
#      of a static's address" into a read AT that address, with no message
#      (esp-rs/rust#283); 1.97 and 1.98.0 stop with an error on the same code.
#      From 1.99 esp-hal 1.1.1 does not link either, and an image forced past
#      that never reaches main (esp-rs/esp-hal#6497). Raise NEWEST_ESP only
#      with #283 fixed in that release and an esp-hal that has #6497.
#
# ✅ RESOLVED (2026-08-26): the full ui/cyd scene builds AND renders on the S3
# (JP glass-verified "gui looks good"). The LINK-ONLY cropped-C6 fallback this
# script once carried is RETIRED — the build command below uses the real
# board-esp32s3-cyd feature, no fallback branch. Do not reintroduce the
# fallback language; it would be a correct-sounding claim about a dead limit.
#
# Historical record, kept because the failure mode is subtle and could recur:
# the ui/cyd scene once crashed rustc's Xtensa isel —
#   LLVM ERROR: Cannot select: XtensaISD::PCREL_WRAPPER TargetConstantPool
#     [2 x float] [1.0, 0.0]   (symbol: InnerCydBacklightToggle...inits0_0)
# at opt 1/2/3 fat LTO (thin LTO: scavenger crash; lto=off: spill crash).
# BISECTED to CydBacklightToggle's one float-expression binding
# (`property <bool> on: root.value > 0.5;`): ANY float arithmetic in that
# component's bindings triggered it; float-free bindings were safe. FIX
# (landed): the on/off bool is pushed FROM RUST alongside set_brightness so
# the component carries no float expressions. A toolchain bump was NOT the
# path — espup 1.95.0.0 and 1.98.0.0 both crashed identically.
set -euo pipefail
cd "$(dirname "$0")/.."
TRIPLE=xtensa-esp32s3-none-elf
# The station's signing key is not forwarded like SCRY_TOKEN below: it would sit on two command lines. It belongs in
# the gitignored .cargo/config.toml [env], which is copied. Refused here, or the image would silently send the old token.
if [ -n "${SCRY_SIGN_KEY:-}" ]; then
    echo "build-s3.sh: SCRY_SIGN_KEY is set in the environment; put it in .cargo/config.toml [env] and unset it" >&2
    exit 2
fi
. tools/hosts-env.sh
BH="${BUILD_HOST:?set BUILD_HOST (tools/hosts.example.env)}"

# Before anything is copied: see 5. above. A version that cannot be read is refused too.
NEWEST_ESP=1.98.0.0
ESP_SAYS=$(ssh "$BH" "export PATH=\$HOME/.cargo/bin:\$PATH && rustc +esp --version") || ESP_SAYS=
ESP_VER=$(sed -n 's/^rustc .*(\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\))$/\1/p' <<<"$ESP_SAYS")
if [ -z "$ESP_VER" ] || [ "$(printf '%s\n' "$ESP_VER" "$NEWEST_ESP" | sort -V | tail -1)" != "$NEWEST_ESP" ]; then
    echo "build-s3.sh: the esp toolchain on the build host is '${ESP_SAYS:-not readable}'; this firmware needs $NEWEST_ESP or older (espup install --toolchain-version $NEWEST_ESP), newer ones build wrong code without a message" >&2
    exit 4
fi

# Sync through remotebuild's own rsync path (worktree isolation, config fallback,
# sigil hash hand-off) by running a no-op check first would double-build; do
# the same steps it does, minimally:
HASH="$(bash tools/build_hash.sh 2>/dev/null || echo unknown)"
rsync -az --delete --mkpath --exclude '/target' --exclude '/.git' --exclude '.claude' \
    ./ "$BH:remotebuild/esp32c6-watch/" >&2
if [ -f .cargo/config.toml ]; then
    rsync -az .cargo/config.toml "$BH:remotebuild/esp32c6-watch/.cargo/config.toml" >&2
fi

# The ui/cyd scene builds since the CydBacklightToggle workaround (the
# Rust-pushed on-state) landed — the LINK-ONLY C6-scene fallback is retired.
# Station builds (`--features scry`) bake SCRY_HOST / SCRY_TOKEN via option_env!;
# forward them ONLY when set (an exported empty SCRY_HOST would bake "" and the
# station would dial nowhere). The token never lands in the tree.
SCRY_ENV=""
if [ -n "${SCRY_TOKEN:-}" ]; then SCRY_ENV="$SCRY_ENV SCRY_TOKEN='$SCRY_TOKEN'"; fi
if [ -n "${SCRY_HOST:-}" ]; then SCRY_ENV="$SCRY_ENV SCRY_HOST='$SCRY_HOST'"; fi

ssh "$BH" "cd ~/remotebuild/esp32c6-watch \
  && export PATH=\$HOME/.cargo/bin:\$PATH && source ~/export-esp.sh \
  && export RUSTFLAGS='-C llvm-args=-mtext-section-literals' CARGO_PROFILE_RELEASE_OPT_LEVEL=2 WATCH_BUILD_HASH='$HASH'$SCRY_ENV \
  && cargo +esp build --release --no-default-features --features board-esp32s3-cyd \
       --target $TRIPLE --bin esp32c6-watch $*"

mkdir -p "target/$TRIPLE/release"
rsync -az "$BH:remotebuild/esp32c6-watch/target/$TRIPLE/release/esp32c6-watch" \
    "target/$TRIPLE/release/esp32c6-watch" >&2
echo "fetched target/$TRIPLE/release/esp32c6-watch" >&2
SIGIL=$(grep -a -o 'WSIGIL:[^|]*|[^|]*|v[0-9][0-9.]*' "target/$TRIPLE/release/esp32c6-watch" | sed -n 1p || true)
if [ -z "$SIGIL" ]; then
    echo "build-s3.sh: no WSIGIL stamp in the fetched image, so it is not this firmware or not whole; do not flash it" >&2
    exit 3
fi
echo "$SIGIL"

# The stack gap, measured as the boot check in src/main.rs does, against the floor it has for this board (every board
# but the C6). Under it the image panics at boot, where only a serial line would show it.
NM=$(command -v llvm-nm || command -v nm || true)
GAP=$("${NM:-false}" "target/$TRIPLE/release/esp32c6-watch" 2>/dev/null \
    | awk '$3 == "_stack_start" {s = $1} $3 == "_stack_end" {e = $1} END {print s, e}') || GAP=
FLOOR=$(grep -A1 'cfg(not(feature = "board-waveshare-c6"))' src/main.rs \
    | sed -n 's/^ *const STACK_FLOOR: usize = \([0-9][0-9]*\) \* 1024;.*/\1/p') || FLOOR=
if ! [[ "$GAP" =~ ^([0-9a-f]+)\ ([0-9a-f]+)$ && "$FLOOR" =~ ^[0-9]+$ ]]; then
    echo "build-s3.sh: cannot measure the stack gap of this image (nm, its stack symbols, or STACK_FLOOR in src/main.rs); do not flash it" >&2
    exit 5
fi
GAP=$((0x${GAP% *} - 0x${GAP#* })); FLOOR=$((FLOOR * 1024))
if [ "$GAP" -lt "$FLOOR" ]; then
    echo "build-s3.sh: stack gap $GAP B is under the $FLOOR B floor: this image panics at boot; do not flash it. Trim the main heap_allocator! or static RAM, never the floor" >&2
    exit 5
fi
echo "stack gap $GAP B, $((GAP - FLOOR)) B over the $FLOOR B floor"

# A station build: say how it proves itself, read from the image, not from the settings. A legacy image sends its key
# over the network in clear, and nothing else would show that before it is flashed. The mark alone makes an image a
# station (--all-features names no scry); naming scry makes the mark required.
MARK=$(grep -a -o 'SCRYAUTH:[a-z-]*|' "target/$TRIPLE/release/esp32c6-watch" | sort -u || true)
case "$MARK $*" in *SCRYAUTH:*|*scry*)
    case "$MARK" in
        'SCRYAUTH:signed|') echo "scry station: signs every call, no key is sent" ;;
        'SCRYAUTH:clear-token|') echo "WARNING: scry station: LEGACY image, it sends SCRY_TOKEN over the network in clear (set SCRY_SIGN_KEY in .cargo/config.toml [env])" >&2 ;;
        'SCRYAUTH:no-key|') echo "WARNING: scry station: no key in this image, the glass will refuse it (set SCRY_SIGN_KEY in .cargo/config.toml [env])" >&2 ;;
        *) echo "build-s3.sh: cannot tell from the image how this scry station proves itself; do not flash it" >&2; exit 3 ;;
    esac ;;
esac
