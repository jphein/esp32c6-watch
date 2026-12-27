#!/usr/bin/env bash
# lan-addr-audit.sh: no private-range (RFC 1918) IPv4 address in any tracked file.
#
# This repo is public. A LAN address in a compiled-in default, a doc or a flow
# file tells the world the shape of a home network. The real addresses live in
# the gitignored .cargo/config.toml [env] (see .cargo/config.example.toml);
# everything tracked carries RFC 5737 documentation addresses
# (192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24) instead.
#
# Exit 0: none found. Exit 1: prints "LAN <file>:<line>" per finding (the
# matched text is not echoed, so the log never repeats the address).
# Exit 2: environment problem, or the positive control failed.
# LAN_AUDIT_ROOT=<dir> audits a git work tree other than this one (tests).
#
# SCOPE. What it catches: an RFC 1918 address (10/8, 172.16/12, 192.168/16) written as a dotted quad (spaces
# around the dots and leading zeros allowed), as Ipv4Addr/Ipv4Address/IpAddress::v4/Ipv4Cidr::new(a, b, c, d), as
# an exactly-four-octet array [a, b, c, d] (also split over lines), and as dotted hex, a hex integer or a hex
# octet array. Version strings (a digit or dot just before the address) are left alone on purpose.
# KNOWN MISSES (by design or cost; each needs intent or is not RFC 1918): a decimal integer (167838209); a
# three-octet CIDR (10.1.2); IPv6 (ULA, link-local); an address built by concatenation or formatting; an array
# of mixed hex and decimal ([0x0a, 1, 2, 3]); a comma list with no brackets; `new (` with a space; a from(u32)
# call; percent-encoded dots; a binary file (grep -I); 100.64/10, 169.254/16 and 127/8 (not RFC 1918); host
# names and network-layout words (a separate PR).
# FALSE POSITIVES the byte-shaped patterns give: an ARGB constant (0xC0A80000), a mask, a CRC polynomial, a hash
# fragment, a lookup table ([10, 20, 30, 40]). Put `lan-audit: ok-bytes <reason>` in a comment on that LINE (the reason, three or more characters, is required; a bare marker hides nothing): it hides the
# hex-integer, hex-array and decimal-array findings of that line only. It does NOT hide a dotted address, spaced
# dots, dotted hex or a new(...) call on the same line, and it is not read by the multi-line helper.
# Comments between the elements of a multi-line list (// and # to the end of the line, /* */) are skipped; /* */ is read
# both ways (nesting, as Rust does, and ending at the first */), and a hit in either counts. Linear in the file size.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd) || exit 2   # the helper next to this script, wherever the cwd is
cd "${LAN_AUDIT_ROOT:-$HERE/..}" || exit 2
RE='(^|[^0-9.])(0*10 *\. *[0-9]{1,3}|0*192 *\. *0*168|0*172 *\. *0*(1[6-9]|2[0-9]|3[01])) *\. *[0-9]{1,3} *\. *[0-9]{1,3}([^0-9]|$)'   # dotted: spaces and leading zeros allowed
RE2='(Ipv4Addr(ess)?::new|IpAddress::v4|Ipv4Cidr::new)\( *(10|192, *168|172, *(1[6-9]|2[0-9]|3[01])), *[0-9]{1,3}, *[0-9]{1,3}([^0-9]|$)'   # Ipv4Address::new(10, 0, 6, 1)
RE3='\[ *(10, *[0-9]{1,3}|192, *168|172, *(1[6-9]|2[0-9]|3[01])), *[0-9]{1,3}, *[0-9]{1,3} *\]'   # a bare octet array: [10, 0, 6, 107]
HX='0x0*[0-9a-f]{1,2}'
RE4='(^|[^0-9a-z_.])(0x0*0a *\. *'"$HX"'|0x0*c0 *\. *0x0*a8|0x0*ac *\. *0x0*1[0-9a-f]) *\. *'"$HX"' *\. *'"$HX"'([^0-9a-z]|$)'   # dotted hex
RE5='(^|[^0-9a-z_])(0x0*0a[0-9a-f]{6}|0x0*c0a8[0-9a-f]{4}|0x0*ac1[0-9a-f][0-9a-f]{4})([^0-9a-z_]|$)'   # a hex integer
RE6='\[ *(0x0*0a *, *'"$HX"'|0x0*c0 *, *0x0*a8|0x0*ac *, *0x0*1[0-9a-f]) *, *'"$HX"' *, *'"$HX"' *\]'   # a hex octet array
# Positive control: the pattern must see an address, and must pass an RFC 5737 one.
printf 'x 10.1.2.3 y\n' | grep -qE "$RE" || { echo "audit: pattern misses 10/8" >&2; exit 2; }
printf 'x 192.168.0.1:80\n' | grep -qE "$RE" || { echo "audit: pattern misses 192.168/16" >&2; exit 2; }
printf 'x 172.20.0.1\n' | grep -qE "$RE" || { echo "audit: pattern misses 172.16/12" >&2; exit 2; }
if printf 'x 192.0.2.10:1883 and 1.10.0.0.9\n' | grep -qE "$RE"; then
  echo "audit: pattern flags a documentation address" >&2; exit 2
fi
printf 'Ipv4Address::new(10, 0, 6, 129)' | grep -qE "$RE2" || { echo "audit: comma pattern misses" >&2; exit 2; }
printf 'Ipv4Address::new(192, 0, 2, 11)' | grep -qE "$RE2" && { echo "audit: comma pattern flags 192.0.2" >&2; exit 2; }
printf 'let a = [10, 0, 6, 107];' | grep -qE "$RE3" || { echo "audit: array pattern misses" >&2; exit 2; }
printf 'let a = [192, 0, 2, 107];' | grep -qE "$RE3" && { echo "audit: array pattern flags 192.0.2" >&2; exit 2; }
printf 'x 10 . 1 . 2 . 3' | grep -qE "$RE" || { echo "audit: spaced pattern misses" >&2; exit 2; }
printf 'x 010.001.002.003' | grep -qE "$RE" || { echo "audit: leading-zero pattern misses" >&2; exit 2; }
printf 'x 10.1.2.3456' | grep -qE "$RE" && { echo "audit: pattern flags a four-digit octet" >&2; exit 2; }
printf 'x 0x0a.0x01.0x02.0x03' | grep -iqE "$RE4" || { echo "audit: dotted hex pattern misses" >&2; exit 2; }
printf 'x 0x0a010203;' | grep -iqE "$RE5" || { echo "audit: hex integer pattern misses" >&2; exit 2; }
printf 'x [0x0a, 0x00, 0x06, 0x6b]' | grep -iqE "$RE6" || { echo "audit: hex array pattern misses" >&2; exit 2; }
printf 'x 0x0a, 0x0a0b, 0xff0000, [0x0a, 0x0b, 0x0c, 0x0d, 0x0e]' | grep -iqE -e "$RE4" -e "$RE5" -e "$RE6" && { echo "audit: a hex pattern flags a non-address" >&2; exit 2; }
git rev-parse --git-dir >/dev/null 2>&1 || { echo "audit: not a git tree" >&2; exit 2; }
# Cargo.lock holds crate versions, and the audit and its rows carry private-range addresses ON PURPOSE (the
# positive controls and the rows that must go red), so those paths (and the multi-line helper, whose self-test holds multi-line samples) are not scanned by git grep.
# A marker counts only with a reason after it: `lan-audit: ok-bytes <reason>`, whitespace first and at least three
# non-space characters (so a bare marker, `ok-bytes:`, `ok-bytes x` and `ok-bytes */` hide nothing). Read on the
# line's content, never on the file name.
MARK='lan-audit: ok-bytes'
unmarked() { awk -F: -v m="$MARK" '{ c = $0; sub(/^[^:]*:[^:]*:/, "", c); i = index(c, m); if (i) { r = substr(c, i + length(m)); if (r ~ /^[ \t]+[^ \t]{3}/) next } print }'; }
EXC=(':!Cargo.lock' ':!tools/lan-addr-audit.sh' ':!tools/test-lan-addr-audit.sh' ':!tools/lan-addr-multiline.py')
out=$(
  { git grep -InE -e "$RE" -e "$RE2" -- . "${EXC[@]}" | cut -d: -f1,2                      # dotted and new(...): never markable
    git grep -InEi -e "$RE4" -- . "${EXC[@]}" | cut -d: -f1,2                               # dotted hex: never markable
    git grep -InE -e "$RE3" -- . "${EXC[@]}" | unmarked | cut -d: -f1,2             # [a, b, c, d]: the marker may hide it
    git grep -InEi -e "$RE5" -e "$RE6" -- . "${EXC[@]}" | unmarked | cut -d: -f1,2  # hex integer / hex array: the marker may hide it
    python3 -I "$HERE/lan-addr-multiline.py"   # git grep is line-based: this half reads files whole
  } | sort -u)
[ -z "$out" ] && exit 0
sed 's/^/LAN /' <<<"$out"
exit 1
