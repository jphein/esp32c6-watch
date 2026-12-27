#!/usr/bin/env bash
# test-lan-addr-audit.sh: rows for tools/lan-addr-audit.sh, each in a throwaway git tree (LAN_AUDIT_ROOT).
# Exit 0 all rows pass, 1 a row failed, 2 environment.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
AUDIT="$PWD/tools/lan-addr-audit.sh"
base=${TMPDIR:-${XDG_CACHE_HOME:-$HOME/.cache}}; mkdir -p "$base" || exit 2
work=$(mktemp -d "$base/lan-audit-test.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
fail=0
row() {   # row <name> <file> <content> <expect-rc>
  local name=$1 file=$2 content=$3 want=$4 t="$work/t" out rc
  rm -rf "$t"; mkdir -p "$t" && git -C "$t" init -q || exit 2
  mkdir -p "$t/$(dirname "$file")"; printf '%s\n' "$content" >"$t/$file"
  git -C "$t" add -f "$file" >/dev/null 2>&1
  out=$(LAN_AUDIT_ROOT="$t" "$AUDIT" 2>&1); rc=$?
  if [ "$rc" -ne "$want" ]; then echo "FAIL $name (rc=$rc, want $want)"; fail=1
  elif [ "$want" -eq 1 ] && ! grep -q "^LAN $file:1\$" <<<"$out"; then echo "FAIL $name (no 'LAN $file:1' line)"; fail=1
  elif [ "$want" -eq 1 ] && grep -qE '[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+' <<<"$out"; then echo "FAIL $name (the report echoes an address)"; fail=1
  else echo "ok   $name"; fi
}
row "10/8 in a doc is red"            README.md   "host 10.1.2.3 here" 1
row "192.168/16 with a port is red"   a.rs        "const X: &str = \"192.168.0.5:80\";" 1
row "172.16/12 low edge is red"       b.md        "at 172.16.0.1." 1
row "172.31 high edge is red"         b.md        "at 172.31.255.254" 1
row "172.32 is public, green"         b.md        "at 172.32.0.1" 0
row "172.15 is public, green"         b.md        "at 172.15.0.1" 0
row "comma form new(10, ..) is red"   c.rs        "let a = Ipv4Address::new(10, 0, 6, 129);" 1
row "comma form 192, 168 is red"      c.rs        "let a = Ipv4Addr::new(192, 168, 1, 7);" 1
row "bare octet array [10, ..] is red"  h.rs   "let ip = [10, 0, 6, 107];" 1
row "bare octet array [192, 168, ..] is red"  h.rs "f([192, 168, 1, 7], 80)" 1
row "bare octet array 172.20 is red"  h.rs "f([172, 20, 0, 1])" 1
row "bare octet array 192.0.2 is green"  h.rs "let ip = [192, 0, 2, 107];" 0
row "a longer numeric array is green"  i.rs "let span = [10, 11, 12, 13, 14, 15, 16, 17];" 0
row "RFC 5737 192.0.2 is green"       d.md        "mqtt 192.0.2.10:1883" 0
row "RFC 5737 comma form is green"    d.rs        "Ipv4Address::new(192, 0, 2, 11)" 0
row "a version string is green"       e.md        "ota 1.10.0.0.9 and v110.1.2.3" 0
row "Cargo.lock is excluded"          Cargo.lock  "version = \"10.1.2.3\"" 0
row "a four-digit last octet is no address, green" g.md "id 10.1.2.3456" 0
row "the audit script itself is not scanned"  tools/lan-addr-audit.sh "x 10.1.2.3" 0
row "its rows file is not scanned"  tools/test-lan-addr-audit.sh "x 10.1.2.3" 0
row "address at end of line is red"   f.md        "to 10.20.30.40" 1
exit $fail
