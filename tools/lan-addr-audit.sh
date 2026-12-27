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
set -u
cd "${LAN_AUDIT_ROOT:-$(dirname "${BASH_SOURCE[0]}")/..}" || exit 2
RE='(^|[^0-9.])(10\.[0-9]{1,3}|192\.168|172\.(1[6-9]|2[0-9]|3[01]))\.[0-9]{1,3}\.[0-9]{1,3}([^0-9]|$)'
RE2='(Ipv4Addr(ess)?::new|IpAddress::v4|Ipv4Cidr::new)\( *(10|192, *168|172, *(1[6-9]|2[0-9]|3[01])), *[0-9]{1,3}, *[0-9]{1,3}([^0-9]|$)'   # Ipv4Address::new(10, 0, 6, 1)
RE3='\[ *(10, *[0-9]{1,3}|192, *168|172, *(1[6-9]|2[0-9]|3[01])), *[0-9]{1,3}, *[0-9]{1,3} *\]'   # a bare octet array: [10, 0, 6, 107]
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
git rev-parse --git-dir >/dev/null 2>&1 || { echo "audit: not a git tree" >&2; exit 2; }
# Cargo.lock holds crate versions, and the audit and its rows carry private-range addresses ON PURPOSE (the
# positive controls and the rows that must go red), so those three paths are not scanned.
out=$(git grep -InE -e "$RE" -e "$RE2" -e "$RE3" -- . ':!Cargo.lock' ':!tools/lan-addr-audit.sh' ':!tools/test-lan-addr-audit.sh' | cut -d: -f1,2)
[ -z "$out" ] && exit 0
sed 's/^/LAN /' <<<"$out"
exit 1
