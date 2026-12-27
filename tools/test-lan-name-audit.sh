#!/usr/bin/env bash
# test-lan-name-audit.sh: rows for tools/lan-name-audit.sh, each in a throwaway git tree with a synthetic list.
# Exit 0 all rows pass, 1 a row failed, 2 environment.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
AUDIT="$PWD/tools/lan-name-audit.sh"
base=${TMPDIR:-${XDG_CACHE_HOME:-$HOME/.cache}}; mkdir -p "$base" || exit 2
work=$(mktemp -d "$base/lan-name-test.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
fail=0
# row <name> <list-text|-NONE-|-UNREADABLE-> <file> <content> <want-rc> [want-text]
row() {
  local name=$1 list=$2 file=$3 content=$4 want=$5 text=${6:-} t="$work/t" out rc lf=""
  rm -rf "$t"; mkdir -p "$t" && git -C "$t" init -q || exit 2
  mkdir -p "$t/$(dirname "$file")"; printf '%s\n' "$content" >"$t/$file"; git -C "$t" add -f "$file" >/dev/null 2>&1
  case $list in
    -NONE-) lf="$work/none" ;;
    -UNREADABLE-) lf="$work/missing" ;;
    *) printf '%s\n' "$list" >"$work/list"; lf="$work/list" ;;
  esac
  if [ "$list" = -NONE- ]; then
    out=$(LAN_AUDIT_ROOT="$t" "$AUDIT" 2>&1); rc=$?
  else
    out=$(LAN_NAMES_FILE="$lf" LAN_AUDIT_ROOT="$t" "$AUDIT" 2>&1); rc=$?
  fi
  if [ "$rc" -ne "$want" ]; then echo "FAIL $name (rc=$rc, want $want)"; fail=1
  elif [ "$want" -eq 1 ] && ! grep -q "^NAME $file:1\$" <<<"$out"; then echo "FAIL $name (no 'NAME $file:1' line)"; fail=1
  elif [ -n "$text" ] && ! grep -q "$text" <<<"$out"; then echo "FAIL $name (output lacks '$text')"; fail=1
  elif [ "$want" -eq 1 ] && grep -qiE 'zzhost|zzdev|zznet|zzone|zztwo|[0-9a-f]{2}:[0-9a-f]{2}:[0-9a-f]{2}:[0-9a-f]{2}' <<<"$out"; then echo "FAIL $name (the report echoes the matched text)"; fail=1
  else echo "ok   $name"; fi
}
row "a listed host name is red"               'zzhost'        a.md "build on zzhost now" 1
row "matching is case-insensitive"            'zzhost'        a.md "build on ZZHost now" 1
row "a second pattern in the list is red"     $'zzhost\nzzdev' a.md "flash zzdev here" 1
row "a regex pattern with a word boundary"    '\bzzhost\b'    a.md "on zzhost." 1
row "a word boundary spares a longer word"    '\bzzhost\b'    a.md "on zzhostile ground" 0
row "a clean tree is green"                   'zzhost'        a.md "nothing here" 0
row "a comment line in the list is ignored"   $'# zzhost\nzzdev' a.md "see # zzhost here" 0
row "a blank list line matches nothing"       $'\nzzdev'      a.md "text" 0
row "an empty list is an error"               ''              a.md "on zzhost" 2 "holds no pattern"
row "a list of only comments is an error"     $'# zzhost\n# zzdev' a.md "on zzhost" 2 "holds no pattern"
row "a list of only blank lines is an error"  $'\n  \n'      a.md "on zzhost" 2 "holds no pattern"
row "a BOM, CRLF, comment-only list is an error" $'\xEF\xBB\xBF# zzhost\r\n\r' a.md "on zzhost" 2 "holds no pattern"
row "a list of only @mac is not empty"        '@mac'          a.md "nothing here" 0
row "no list file is green with a note"       -NONE-          a.md "on zzhost" 0 "no pattern list"
row "a LAN_NAMES_FILE that cannot be read is an error" -UNREADABLE- a.md "x" 2
row "the report names a file:line, not the text" 'zznet'      sub/b.rs $'zznet' 1
row "a name on line 1 of a nested file is red" 'zznet'        sub/dir/c.rs "zznet" 1
row "@mac flags a real-looking MAC"           '@mac'          a.md "id 02:aa:bb:cc:dd:ee x" 1
row "@mac flags an upper-case MAC"            '@mac'          a.md "id 02:AA:BB:CC:DD:EE" 1
row "@mac spares the RFC 7042 documentation range" '@mac'     a.md "id 00:00:5E:00:53:01" 0
row "@mac spares a five-pair string"          '@mac'          a.md "id 02:aa:bb:cc:dd" 0
row "@mac with another pattern: both work"    $'@mac\nzzone'  a.md "on zzone" 1
row "the audit script itself is not scanned"  'zzhost'        tools/lan-name-audit.sh "zzhost" 0
row "its rows file is not scanned"            'zzhost'        tools/test-lan-name-audit.sh "zzhost" 0
row "a pattern that matches nothing is green" 'zznever'       a.md "on zzhost" 0
# a pattern git grep cannot compile must fail the run, never read as "no listed name"
row "an invalid regex in the list is an error, not a pass"   '[zzhost'        a.md "on zzhost" 2 "git grep"
row "an invalid regex after a good one is an error too"       $'zzdev\n(zzhost' a.md "on zzdev" 2 "git grep"
row "an invalid regex with @mac is an error"                  $'@mac\n[zzhost'  a.md "x" 2 "git grep"
row "a valid regex with brackets still works"                 '[z]zhost'        a.md "on zzhost" 1
# the positive control: a git whose grep finds nothing in the planted tree must stop the run
stub="$work/stubbin"; mkdir -p "$stub"
real_git=$(command -v git)
cat >"$stub/git" <<STUB
#!/usr/bin/env bash
[ "\${1:-}" = grep ] && exit 1
exec "$real_git" "\$@"
STUB
chmod +x "$stub/git"
t="$work/t2"; rm -rf "$t"; mkdir -p "$t"; git -C "$t" init -q; echo "on zzhost" >"$t/a.md"; git -C "$t" add a.md; echo zzhost >"$work/list"
out=$(PATH="$stub:$PATH" LAN_NAMES_FILE="$work/list" LAN_AUDIT_ROOT="$t" "$AUDIT" 2>&1); rc=$?
{ [ $rc -eq 2 ] && grep -q "positive control" <<<"$out"; } && echo "ok   a matcher that finds nothing in the planted tree stops the run (rc 2)" || { echo "FAIL a blind matcher must stop the run (rc=$rc)"; fail=1; }
cat >"$stub/git" <<STUB
#!/usr/bin/env bash
case " \$* " in *" -InEo "*) exit 2 ;; esac
exec "$real_git" "\$@"
STUB
echo '@mac' >"$work/list2"
out=$(PATH="$stub:$PATH" LAN_NAMES_FILE="$work/list2" LAN_AUDIT_ROOT="$t" "$AUDIT" 2>&1); rc=$?
{ [ $rc -eq 2 ] && grep -q "MAC check" <<<"$out"; } && echo "ok   a failing MAC scan is an error, not a pass" || { echo "FAIL a failing MAC scan must stop the run (rc=$rc)"; fail=1; }
rm -f "$stub/git"
out=$(LAN_NAMES_FILE="$work/list" LAN_AUDIT_ROOT="$t" "$AUDIT" 2>&1); rc=$?
{ [ $rc -eq 1 ] && grep -q "^NAME a.md:1$" <<<"$out"; } && echo "ok   the same tree with the real git is red" || { echo "FAIL the same tree with the real git is red (rc=$rc)"; fail=1; }
# ---- round 2 of #154: dash-separated MACs, and a list that cannot be read must never read as "no list"
row "@mac flags a dash-separated MAC"         '@mac'          a.md "id 02-aa-bb-cc-dd-ee x" 1
row "@mac flags an upper-case dash MAC"       '@mac'          a.md "id 02-AA-BB-CC-DD-EE" 1
row "@mac spares the documentation range written with dashes" '@mac' a.md "id 00-00-5E-00-53-01" 0
row "@mac spares a five-pair dash string"     '@mac'          a.md "id 02-aa-bb-cc-dd" 0
row "a list that starts with a UTF-8 BOM still matches its first pattern" $'\xef\xbb\xbfzzhost' a.md "on zzhost" 1
row "a list with CRLF line endings still matches" $'zzhost\r\nzzdev\r' a.md "on zzdev" 1
# each must stop for the reason it names: the empty-list exit 2 below it must not stand in for this check
mkt() { rm -rf "$work/t3"; mkdir -p "$work/t3" && git -C "$work/t3" init -q && printf 'on zzhost\n' >"$work/t3/a.md" && git -C "$work/t3" add a.md; }
# a scratch base that does not exist yet (a fresh CI runner has no ~/.cache) is made, never a "no scratch dir" stop
mkt; printf 'zzhost\n' >"$work/list"; out=$(env -u TMPDIR XDG_CACHE_HOME="$work/fresh-cache/sub" LAN_NAMES_FILE="$work/list" LAN_AUDIT_ROOT="$work/t3" "$AUDIT" 2>&1); rc=$?
[ $rc -eq 1 ] && grep -q "^NAME a.md:1\$" <<<"$out" && echo "ok   a scratch base that does not exist yet is made" || { echo "FAIL a scratch base that does not exist yet is made (rc=$rc: $(head -1 <<<"$out"))"; fail=1; }
mkt; out=$(LAN_NAMES_FILE="$work" LAN_AUDIT_ROOT="$work/t3" "$AUDIT" 2>&1); rc=$?
[ $rc -eq 2 ] && grep -q "not a readable file" <<<"$out" && echo "ok   a LAN_NAMES_FILE that is a directory is an error" || { echo "FAIL a LAN_NAMES_FILE that is a directory is an error (rc=$rc)"; fail=1; }
mkt; ln -s "$work/does-not-exist" "$work/t3/.lan-names.local"; out=$(LAN_AUDIT_ROOT="$work/t3" "$AUDIT" 2>&1); rc=$?
[ $rc -eq 2 ] && grep -q "not a readable file" <<<"$out" && echo "ok   a dangling .lan-names.local symlink is an error, not 'no list'" || { echo "FAIL a dangling default list is an error (rc=$rc)"; fail=1; }
mkt; mkdir "$work/t3/.lan-names.local"; out=$(LAN_AUDIT_ROOT="$work/t3" "$AUDIT" 2>&1); rc=$?
[ $rc -eq 2 ] && grep -q "not a readable file" <<<"$out" && echo "ok   a default list that is a directory is an error" || { echo "FAIL a default list that is a directory is an error (rc=$rc)"; fail=1; }
if [ "$(id -u)" = 0 ]; then echo "ok   unreadable default list: skipped as root"; else
  mkt; printf 'zzhost\n' >"$work/t3/.lan-names.local"; chmod 000 "$work/t3/.lan-names.local"; out=$(LAN_AUDIT_ROOT="$work/t3" "$AUDIT" 2>&1); rc=$?
  chmod 600 "$work/t3/.lan-names.local"
  [ $rc -eq 2 ] && grep -q "not a readable file" <<<"$out" && echo "ok   a default list that exists but cannot be read is an error" || { echo "FAIL an unreadable default list is an error (rc=$rc)"; fail=1; }
fi
mkt; printf 'zzhost\n' >"$work/t3/.lan-names.local"; out=$(LAN_AUDIT_ROOT="$work/t3" "$AUDIT" 2>&1); rc=$?
[ $rc -eq 1 ] && echo "ok   control: the same default list, readable, finds the name" || { echo "FAIL control: readable default list (rc=$rc)"; fail=1; }
exit $fail
