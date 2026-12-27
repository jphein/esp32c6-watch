#!/usr/bin/env bash
# lan-name-audit.sh: no host, device or network-layout name in a tracked file (Flow 4f5a2bf9, the names half).
#
# The public tree must not name the machines or the network it was built on. The list of what to look for is
# itself private, so it is NOT in this file: it is read from a local, gitignored file (default
# `.lan-names.local` in the repo root, or the path in LAN_NAMES_FILE). One extended regular expression per line,
# matched case-insensitively; blank lines and lines starting with `#` are ignored. The line `@mac` turns on the
# built-in check for a MAC address (six hex pairs separated by colons or by dashes), which ignores the RFC 7042
# documentation range 00:00:5E:00:53:xx (and 00-00-5E-00-53-xx). A UTF-8 BOM in the list is ignored; CRLF line endings work.
# With no list (CI, a fresh clone) the audit has nothing to look for: it runs its positive control and exits 0,
# saying so. A list that exists but cannot be used (a LAN_NAMES_FILE that is not a readable regular file, a dangling
# or unreadable `.lan-names.local`, a directory in its place, a list with no pattern and no @mac) is an error
# (exit 2), never a silent pass.
#
# Prints "NAME file:line" only, never the matched text. Exit 0 clean (or no list), 1 findings, 2 environment.
# Known misses: a name split by a line break, written with a homoglyph or built by concatenation; binary files;
# anything the list does not name. History is not scanned (only the current tree).
# LAN_AUDIT_ROOT=<dir> audits that git tree instead (tests).
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd) || exit 2
ROOT=${LAN_AUDIT_ROOT:-$(cd "$HERE/.." && pwd)}
cd "$ROOT" || exit 2
list=${LAN_NAMES_FILE:-$ROOT/.lan-names.local}
if [ -n "${LAN_NAMES_FILE:-}" ] && { [ ! -f "$LAN_NAMES_FILE" ] || [ ! -r "$LAN_NAMES_FILE" ]; }; then
  echo "lan-names: LAN_NAMES_FILE is not a readable file" >&2; exit 2
fi
# the default list: absent is "no list"; present (a link, even a dangling one, or anything else) but not a readable
# regular file is an error
if [ -z "${LAN_NAMES_FILE:-}" ] && { [ -e "$list" ] || [ -L "$list" ]; } && { [ ! -f "$list" ] || [ ! -r "$list" ]; }; then
  echo "lan-names: $(basename "$list") exists but is not a readable file" >&2; exit 2
fi
EXC=(':!tools/lan-name-audit.sh' ':!tools/test-lan-name-audit.sh')

# positive control: the matcher must see a planted name in a throwaway tree before it may report "clean"
# the scratch base may not exist yet (a fresh CI runner has no ~/.cache): make it, then the throwaway dir inside it
sbase=${TMPDIR:-${XDG_CACHE_HOME:-$HOME/.cache}}
mkdir -p "$sbase" 2>/dev/null
ctl=$(mktemp -d "$sbase/lan-names-ctl.XXXXXX" 2>/dev/null) || { echo "lan-names: no scratch dir" >&2; exit 2; }
trap 'rm -rf "$ctl"' EXIT
( cd "$ctl" && git init -q && printf 'a zzcontrolname b\n' >f.txt && git add f.txt \
  && printf 'zzcontrolname\n' >pat && git grep -InEi -f pat -- . | grep -q . ) || { echo "lan-names: positive control failed" >&2; exit 2; }

if [ ! -r "$list" ]; then
  echo "lan-names: no pattern list ($(basename "$list")): nothing to look for (control passed)"; exit 0
fi
# the list as text: a leading UTF-8 BOM removed (it would blind the first pattern); CRLF endings are read as they are
ltxt=$(sed -e '1s/^\xEF\xBB\xBF//' "$list")
pats=$(grep -vE '^[[:space:]]*(#|$|@mac[[:space:]]*$)' <<<"$ltxt")
mac=0; grep -qE '^[[:space:]]*@mac[[:space:]]*$' <<<"$ltxt" && mac=1
# a list that exists but names nothing (only comments or blank lines, a truncated copy) is an error, never a pass
if [ -z "$pats" ] && [ "$mac" -eq 0 ]; then
  echo "lan-names: the pattern list holds no pattern and no @mac: nothing would be checked" >&2; exit 2
fi
# git grep exits 0 (match), 1 (none) or 2+ (error, e.g. a pattern it cannot compile): an error must never read as clean
gg() { local o rc; o=$(git grep "$@"); rc=$?; [ "$rc" -gt 1 ] && return "$rc"; printf '%s' "$o"; [ -n "$o" ] && printf '\n'; return 0; }
out=""
if [ -n "$pats" ]; then
  printf '%s\n' "$pats" >"$ctl/pats"
  g=$(gg -InEi -f "$ctl/pats" -- . "${EXC[@]}") || { echo "lan-names: git grep failed on the pattern list (an invalid regex?): nothing was checked" >&2; exit 2; }
  out=$(printf '%s\n' "$g" | cut -d: -f1,2)
fi
if [ "$mac" -eq 1 ]; then
  g=$(gg -InEo -e '([0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}' -- . "${EXC[@]}") || { echo "lan-names: git grep failed on the MAC check: nothing was checked" >&2; exit 2; }
  out=$(printf '%s\n%s\n' "$out" "$(printf '%s\n' "$g" | grep -viE '[:-]00[:-]00[:-]5e[:-]00[:-]53[:-][0-9a-f]{2}$' | cut -d: -f1,2)")
fi
out=$(printf '%s\n' "$out" | grep -v '^$' | sort -u)
[ -z "$out" ] && { echo "lan-names: no listed name in a tracked file"; exit 0; }
while IFS= read -r l; do echo "NAME $l"; done <<<"$out"
exit 1
