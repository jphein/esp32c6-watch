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
row "spaces around the dots are red"        j.md  "host 10 . 1 . 2 . 3 here" 1
row "spaces after the dots are red"         j.md  "host 192. 168. 1. 7" 1
row "leading zeros are red"                 j.md  "host 010.001.002.003" 1
row "leading zeros, 192.168, are red"       j.md  "host 192.168.001.007" 1
row "leading zero on the second octet 168 is red"  j.md  "host 192.0168.1.7" 1
row "leading zeros, 172.16, are red"        j.md  "host 172.016.000.001" 1
row "dotted hex 10/8 is red"                j.md  "host 0x0a.0x01.0x02.0x03" 1
row "dotted hex 192.168 is red"             j.md  "host 0xC0.0xA8.0x01.0x07" 1
row "dotted hex 172.16/12 is red"           j.md  "host 0xac.0x10.0x00.0x01" 1
row "hex integer 10/8 is red"               j.rs  "let ip = 0x0a010203;" 1
row "hex integer 192.168 is red"            j.rs  "let ip = 0xC0A80107;" 1
row "hex integer 172.16/12 is red"          j.rs  "let ip = 0xac100001;" 1
row "hex octet array 10/8 is red"           j.rs  "let ip = [0x0a, 0x00, 0x06, 0x6b];" 1
row "hex octet array 192.168 is red"        j.rs  "let ip = [0xc0, 0xa8, 0x01, 0x07];" 1
row "hex octet array 172.16/12 is red"      j.rs  "let ip = [0xAC, 0x10, 0x00, 0x01];" 1
row "multi-line octet array is red"         k.rs  $'let ip = [\n    10,\n    0,\n    6,\n    107,\n];' 1
row "multi-line new( call is red"           k.rs  $'let ip = Ipv4Address::new(\n    192,\n    168,\n    1,\n    7,\n);' 1
row "multi-line 172.16/12 call is red"      k.rs  $'let ip = Ipv4Addr::new(\n    172, 20,\n    0, 1);' 1
row "a multi-line 8-number array is green"  k.rs  $'let span: [u16; 8] = [\n  10, 11,\n  12, 13, 14, 15, 16, 17,\n];' 0
row "a multi-line RFC 5737 array is green"  k.rs  $'let ip = [\n    192,\n    0,\n    2,\n    107,\n];' 0
row "marker hides a hex constant"            m.rs  "const C: u32 = 0xC0A80000; // lan-audit: ok-bytes ARGB constant" 0
row "marker hides a hex byte array"          m.rs  "const T: [u8; 4] = [0x0a, 0x14, 0x1e, 0x28]; // lan-audit: ok-bytes ARGB constant" 0
row "marker hides a decimal byte array"      m.rs  "const P: [u8; 4] = [10, 20, 30, 40]; // lan-audit: ok-bytes ARGB constant" 0
row "without the marker a hex constant is red"  m.rs "const C: u32 = 0xC0A80000;" 1
row "without the marker a decimal array is red" m.rs "const P: [u8; 4] = [192, 168, 255, 0];" 1
row "the marker cannot hide a dotted address"   m.rs "let h = \"10.1.2.3\"; // lan-audit: ok-bytes ARGB constant" 1
row "the marker cannot hide a dotted address beside a constant" m.rs "let c = 0xC0A80000; let h = \"192.168.1.7\"; // lan-audit: ok-bytes ARGB constant" 1
row "the marker cannot hide a new( call"        m.rs  "let a = Ipv4Address::new(10, 0, 6, 1); // lan-audit: ok-bytes ARGB constant" 1
row "the marker cannot hide spaced dots"        m.rs  "let h = \"10 . 1 . 2 . 3\"; // lan-audit: ok-bytes ARGB constant" 1
row "the marker cannot hide dotted hex"         m.rs  "let h = \"0x0a.0x01.0x02.0x03\"; // lan-audit: ok-bytes ARGB constant" 1
row "a near-marker does not hide"               m.rs  "const C: u32 = 0xC0A80000; // lan-audit: oops" 1
row "a plain comment does not hide"             m.rs  "const C: u32 = 0xC0A80000; // lookup constant" 1
row "the marker prefix alone does not hide"     m.rs  "const C: u32 = 0xC0A80000; // lan-audit: ok" 1
row "a bare marker (no reason) does not hide"      m.rs  "const C: u32 = 0xC0A80000; // lan-audit: ok-bytes" 1
row "a marker with a one-word short reason does not hide" m.rs "const C: u32 = 0xC0A80000; // lan-audit: ok-bytes x" 1
row "a marker with a two-character reason does not hide" m.rs "const C: u32 = 0xC0A80000; /* lan-audit: ok-bytes */" 1
row "a marker with a colon and no reason does not hide" m.rs "const C: u32 = 0xC0A80000; // lan-audit: ok-bytes:" 1
row "a marker with no space before the reason does not hide" m.rs "const C: u32 = 0xC0A80000; // lan-audit: ok-bytesARGB" 1
row "a marker with a reason hides a hex constant"   m.rs  "const C: u32 = 0xC0A80000; // lan-audit: ok-bytes ARGB colour" 0
row "a marker with a reason hides a decimal array" m.rs  "const T: [u8; 4] = [10, 20, 30, 40]; // lan-audit: ok-bytes lookup table" 0
row "a reason does not let the marker hide a dotted address" m.rs "let h = \"10.1.2.3\"; // lan-audit: ok-bytes lookup table" 1
row "multi-line array with a line comment per element is red"  k.rs  $'let ip = [\n    10, // net\n    0, // vlan\n    6, // subnet\n    107, // host\n];' 1
row "multi-line array with a block comment between elements is red" k.rs $'let ip = [\n    10, /* a */\n    0,\n    /* b\n       c */ 6,\n    107,\n];' 1
row "multi-line array with an attribute line between elements is red" k.rs $'let ip = [\n    10,\n    #[cfg(any())]\n    0,\n    6,\n    107,\n];' 1
row "multi-line new( call with comments is red"    k.rs  $'let ip = Ipv4Address::new(\n    192, // a\n    168, // b\n    1,\n    7, // c\n);' 1
row "multi-line 172.16 low edge is red"   k.rs $'let a = [\n    172,\n    16,\n    0,\n    1,\n];' 1
row "multi-line 172.31 high edge is red"  k.rs $'let a = [\n    172,\n    31,\n    0,\n    1,\n];' 1
row "multi-line 172.15 is green"          k.rs $'let a = [\n    172,\n    15,\n    0,\n    1,\n];' 0
row "multi-line 172.32 is green"          k.rs $'let a = [\n    172,\n    32,\n    0,\n    1,\n];' 0
row "multi-line 10/8 with a nonzero second octet is red" k.rs $'let a = [\n    10,\n    200,\n    0,\n    1,\n];' 1
row "multi-line 192.169 is green"         k.rs $'let a = [\n    192,\n    169,\n    0,\n    1,\n];' 0
row "a nested block comment hides nothing (Rust nests them)" k.rs $'let a = [\n    10, /* outer /* inner */ still a comment */\n    0,\n    6,\n    107,\n];' 1
row "a doubly nested comment between elements is red" k.rs $'let a = [10, /* /* */ */ 0, 6, 107];' 1
row "a comment opened inside a comment, read without nesting, still shows the address" k.rs $'let a = [ /* a /* b */\n    10,\n    0,\n    6,\n    107,\n];' 1
row "an unterminated block comment swallows the rest of the file" k.rs $'let a = [10, /*\n    0,\n    6,\n    107,\n];' 0
row "/*/ does not close its own comment (read without nesting, the address after the real close shows)" k.rs $'let a = [ /*/ y /* */\n    10,\n    0,\n    6,\n    107,\n];' 1
row "a one-line array with a block comment inside is red" k.rs 'let ip = [10, /* net */ 0, 6, 107];' 1
row "a one-line call with a block comment inside is red" k.rs 'let ip = Ipv4Addr::new(192, /* x */ 168, 1, 7);' 1
row "a one-line array with a block comment, documentation range, is green" k.rs 'let ip = [192, /* x */ 0, 2, 107];' 0
row "a hash comment inside a multi-line array is red" k.py $'ip = [\n    10,  # net\n    0,\n    6,\n    107,\n]' 1
row "a comment between the elements of a documentation-range array is green" k.rs $'let ip = [\n    192, // a\n    0,\n    2,\n    107,\n];' 0
row "a comment between the elements of an 8-number array is green" k.rs $'let a = [\n    10, // a\n    11, 12, 13, 14, 15, 16, 17,\n];' 0
row "a url before the bracket on the same line does not hide a multi-line array" k.rs $'let u = "http://x"; let a = [\n    10,\n    0,\n    6,\n    107,\n];' 1
row "a marker alone on a clean line is fine"    m.rs  "let n = 5; // lan-audit: ok-bytes ARGB constant" 0
row "a short hex number is green"           j.rs  "let x = 0x0a; let y = 0x0a0b;" 0
row "a longer hex array is green"           j.rs  "let x = [0x0a, 0x0b, 0x0c, 0x0d, 0x0e];" 0
row "a hex colour is green"                 j.md  "color #0a0a0a0a and 0xff0000" 0
row "RFC 5737 192.0.2 is green"       d.md        "mqtt 192.0.2.10:1883" 0
row "RFC 5737 comma form is green"    d.rs        "Ipv4Address::new(192, 0, 2, 11)" 0
row "a version string is green"       e.md        "ota 1.10.0.0.9 and v110.1.2.3" 0
row "Cargo.lock is excluded"          Cargo.lock  "version = \"10.1.2.3\"" 0
row "a four-digit last octet is no address, green" g.md "id 10.1.2.3456" 0
row "the audit script itself is not scanned"  tools/lan-addr-audit.sh "x 10.1.2.3" 0
row "its rows file is not scanned"  tools/test-lan-addr-audit.sh "x 10.1.2.3" 0
row "address at end of line is red"   f.md        "to 10.20.30.40" 1
if "$AUDIT" >/dev/null 2>&1; then echo "ok   the audit is clean on this repository's own tracked tree"; else echo "FAIL the audit is clean on this repository's own tracked tree"; fail=1; fi
for k in "reason" "decimal integer" "three-octet CIDR" "IPv6" "concatenat" "mixed hex and decimal" "binary file" "ok-bytes"; do
  if sed -n '1,/^set -u/p' "$AUDIT" | grep -qi "$k"; then echo "ok   the audit header documents: $k"; else echo "FAIL the audit header documents: $k"; fail=1; fi
done
slow() {  # slow <name> <generator-command-producing-the-file-content> : the audit must finish within 8 s and report clean
  local name=$1 gen=$2 t="$work/t" rc
  rm -rf "$t"; mkdir -p "$t" && git -C "$t" init -q || exit 2
  eval "$gen" >"$t/big.rs"; git -C "$t" add -f big.rs >/dev/null 2>&1
  LAN_AUDIT_ROOT="$t" timeout -k 2 8 "$AUDIT" >/dev/null 2>&1; rc=$?
  if [ "$rc" -eq 0 ]; then echo "ok   $name"; else echo "FAIL $name (rc=$rc; 124/137 = too slow)"; fail=1; fi
}
slow "200 kB of (/* finishes in time" 'head -c 200000 /dev/zero | tr "\0" "x" | sed "s/xxx/(\/*/g"'
slow "200 kB of ([ then //  finishes in time" 'head -c 200000 /dev/zero | tr "\0" "x" | sed "s/xxx/([\/\//g"'
slow "200 kB of ( then #  finishes in time" 'head -c 200000 /dev/zero | tr "\0" "x" | sed "s/xx/(#/g"'
slow "200 kB of nested openers then closers finishes in time" 'head -c 100000 /dev/zero | tr "\0" "x" | sed "s/xx/\/*/g"; head -c 100000 /dev/zero | tr "\0" "x" | sed "s/xx/*\//g"'
exit $fail
