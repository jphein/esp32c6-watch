#!/usr/bin/env bash
# test-scry-mode.sh: build-s3.sh says, from the image it fetched, how a station build proves itself to the glass, and
# builds only with a compiler whose output can be trusted, with the flag without which the image does not link; and an
# image whose stack gap is under the boot check's floor is refused here, not by a panic on the board.
#
# ssh and rsync are stand-ins, so nothing is built and no machine is reached. Exit 0 ok, 1 a row failed, 2 environment.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
base=${TMPDIR:-${XDG_CACHE_HOME:-$HOME/.cache}}; mkdir -p "$base" || exit 2
work=$(mktemp -d "$base/scry-mode.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/r/tools" "$work/r/src" "$work/bin" || exit 2
cp src/main.rs "$work/r/src/" || exit 2
cp tools/build-s3.sh tools/hosts-env.sh "$work/r/tools/" || exit 2
# ssh: answers the compiler's version, and keeps every other command (the build) for the rows to read
cat >"$work/bin/ssh" <<'EOF'
#!/bin/sh
case "$*" in *"rustc +esp --version"*) [ -n "$RUSTC_SAYS" ] && echo "$RUSTC_SAYS"; exit "${RUSTC_RC:-0}" ;; esac
echo "$*" >>"$BUILT"
EOF
# rsync: the last argument is where the image goes when it is a fetch
printf '#!/bin/sh\nfor a; do :; done\ncase "$a" in target/*) cp "$IMAGE" "$a" ;; esac\n' >"$work/bin/rsync"
# nm: the image is not an ELF file here, so its stack symbols come from the row
printf '#!/bin/sh\nprintf "%%b" "$NM_SAYS"\nexit "${NM_RC:-0}"\n' >"$work/bin/nm"; cp "$work/bin/nm" "$work/bin/llvm-nm"
chmod +x "$work/bin/"*
fail=0
GOOD='rustc 1.98.0-nightly (fedb58bc9 2026-08-20) (1.98.0.0)'
sym() { printf '%08x B _bss_end\\n%08x A _stack_end\\n%08x A _stack_start\\n' $((0x3fcc0000 - 64)) $((0x3fcc0000)) $((0x3fcc0000 + $1)); }   # sym <gap>
NM_SAYS=$(sym 75340); export NM_SAYS NM_RC=0
export RUSTC_SAYS=$GOOD RUSTC_RC=0 BUILT="$work/built"
row() {   # row <name> <image bytes> <want rc> <want text, or - for no SCRY line> [build-s3 args]
  local name=$1 image=$2 rc=$3 want=$4 got out; shift 4
  : >"$BUILT"
  printf '\0\1xx%b\0%s\0' "$image" "${SIGIL-WSIGIL:a|b|v1.2|}" >"$work/image"
  out=$(env -u SCRY_SIGN_KEY -u SCRY_TOKEN PATH="$work/bin:$PATH" IMAGE="$work/image" BUILD_HOST=stub bash "$work/r/tools/build-s3.sh" "$@" 2>&1); got=$?
  if [ "$got" = "$rc" ] && { [ "$want" = - ] && ! grep -q 'scry station' <<<"$out" || { [ "$want" != - ] && grep -qF -- "$want" <<<"$out"; }; }
  then echo "ok   $name"; else echo "FAIL $name (rc=$got, want $rc and '$want')"; sed 's/^/     /' <<<"$out" | head -5; fail=1; fi
}
S=(--features scry)
row "a signing image says so" 'SCRYAUTH:signed|' 0 "scry station: signs every call" "${S[@]}"
row "a legacy image is called out" 'SCRYAUTH:clear-token|' 0 "WARNING: scry station: LEGACY" "${S[@]}"
row "an image with neither key is called out" 'SCRYAUTH:no-key|' 0 "WARNING: scry station: no key" "${S[@]}"
row "a station image without the mark stops" '' 3 "cannot tell" "${S[@]}"
row "a mark this script does not know stops" 'SCRYAUTH:other|' 3 "cannot tell" "${S[@]}"
row "two different marks stop" 'SCRYAUTH:signed|\0SCRYAUTH:clear-token|' 3 "cannot tell" "${S[@]}"
row "the same mark twice is one mark" 'SCRYAUTH:signed|\0SCRYAUTH:signed|' 0 "signs every call" "${S[@]}"
row "scry in a feature list counts" 'SCRYAUTH:clear-token|' 0 "LEGACY" --features tts,scry
row "--features=scry counts" 'SCRYAUTH:clear-token|' 0 "LEGACY" --features=scry
row "a build that is not a station says nothing" '' 0 -
row "a station built without naming scry is still called out" 'SCRYAUTH:clear-token|' 0 "LEGACY" --all-features
SIGIL='' row "an image without the version stamp says why it stops" 'SCRYAUTH:signed|' 3 "no WSIGIL stamp" "${S[@]}"

# The compiler. 1.98.0.0 is the newest whose output was checked; later ones build wrong code without a word.
tc() {   # tc <name> <what rustc says> <rustc rc> <want rc> <built|not>
  local name=$1 want=$5 was=not
  RUSTC_SAYS=$2 RUSTC_RC=$3 row "$name" 'SCRYAUTH:signed|' "$4" "$([ "$4" = 0 ] && echo 'signs every call' || echo 'build-s3.sh: the esp toolchain')" "${S[@]}"
  [ -s "$BUILT" ] && was=built
  if [ "$was" = "$want" ]; then echo "ok   $name: $want"; else echo "FAIL $name: $was, want $want"; fail=1; fi
}
# For a refusal the wanted text is not a SCRY line, so row's grep reads the whole output.
tc "1.98.0.0 builds" "$GOOD" 0 0 built
tc "1.95.0.0 builds" 'rustc 1.95.0-nightly (95e7c0a5b 2026-04-15) (1.95.0.0)' 0 0 built
tc "1.98.1.0 is refused" 'rustc 1.98.1-nightly (183f762d6 2026-09-08) (1.98.1.0)' 0 4 not
tc "1.98.0.1 is refused" 'rustc 1.98.0-nightly (0123456789 2026-09-01) (1.98.0.1)' 0 4 not
tc "1.99.0.0 is refused" 'rustc 1.99.0-nightly (0123456789 2026-09-30) (1.99.0.0)' 0 4 not
tc "1.100.0.0 is refused" 'rustc 1.100.0-nightly (860c29730 2026-11-16) (1.100.0.0)' 0 4 not
tc "2.0.0.0 is refused" 'rustc 2.0.0-nightly (0123456789 2027-09-30) (2.0.0.0)' 0 4 not
tc "a version that cannot be read is refused" '' 0 4 not
tc "a compiler without the esp version is refused" 'rustc 1.90.0 (1159e78c4 2025-09-14)' 0 4 not
tc "a failed version read is refused" "$GOOD" 1 4 not
row "the build command is kept" 'SCRYAUTH:signed|' 0 "signs every call" "${S[@]}"
if grep -qF -- "RUSTFLAGS='-C llvm-args=-mtext-section-literals'" "$BUILT"; then echo "ok   the build keeps literals in the code"
else echo "FAIL the build lacks -mtext-section-literals: the UI function cannot reach its literals"; fail=1; fi

# The stack gap, by the boot check's own symbols and floor (70 * 1024 for this board).
NM_SAYS=$(sym 75340) row "the stack gap is said" 'SCRYAUTH:signed|' 0 "stack gap 75340 B, 3660 B over the 71680 B floor" "${S[@]}"
NM_SAYS=$(sym 71680) row "a gap of exactly the floor is enough" 'SCRYAUTH:signed|' 0 "stack gap 71680 B, 0 B over" "${S[@]}"
NM_SAYS=$(sym 71679) row "one byte under the floor stops" 'SCRYAUTH:signed|' 5 "panics at boot" "${S[@]}"
NM_SAYS=$(sym 71679) row "an image that is no station is measured too" '' 5 "panics at boot"
NM_SAYS='3fcc0000 A _stack_end\n' row "an image without both symbols stops" 'SCRYAUTH:signed|' 5 "cannot measure the stack gap" "${S[@]}"
NM_RC=1 row "an image nm cannot read stops" 'SCRYAUTH:signed|' 5 "cannot measure the stack gap" "${S[@]}"
python3 -I - "$work/r/src/main.rs" <<'EOF' || exit 2
import sys
p = sys.argv[1]; s = open(p).read(); a = '#[cfg(feature = "board-waveshare-c6")]\n        const STACK_FLOOR: usize = 70 '
assert s.count(a) == 1; open(p, "w").write(s.replace(a, a[:-3] + "90 "))
EOF
row "the other board's floor is not used" 'SCRYAUTH:signed|' 0 "over the 71680 B floor" "${S[@]}"
sed -i 's/const STACK_FLOOR/const OTHER_NAME/' "$work/r/src/main.rs"
row "a floor that cannot be read stops" 'SCRYAUTH:signed|' 5 "cannot measure the stack gap" "${S[@]}"
exit $fail
