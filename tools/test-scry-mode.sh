#!/usr/bin/env bash
# test-scry-mode.sh: build-s3.sh says, from the image it fetched, how a station build proves itself to the glass.
#
# ssh and rsync are stand-ins, so nothing is built and no machine is reached. Exit 0 ok, 1 a row failed, 2 environment.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
base=${TMPDIR:-${XDG_CACHE_HOME:-$HOME/.cache}}; mkdir -p "$base" || exit 2
work=$(mktemp -d "$base/scry-mode.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/r/tools" "$work/bin" || exit 2
cp tools/build-s3.sh tools/hosts-env.sh "$work/r/tools/" || exit 2
printf '#!/bin/sh\nexit 0\n' >"$work/bin/ssh"
# rsync: the last argument is where the image goes when it is a fetch
printf '#!/bin/sh\nfor a; do :; done\ncase "$a" in target/*) cp "$IMAGE" "$a" ;; esac\n' >"$work/bin/rsync"
chmod +x "$work/bin/ssh" "$work/bin/rsync"
fail=0
row() {   # row <name> <image bytes> <want rc> <want text, or - for no SCRY line> [build-s3 args]
  local name=$1 image=$2 rc=$3 want=$4 got out; shift 4
  printf '\0\1xx%b\0WSIGIL:a|b|v1.2|\0' "$image" >"$work/image"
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
exit $fail
