#!/usr/bin/env python3
"""Multi-line half of tools/lan-addr-audit.sh (Flow 4f5a2bf9).

git grep reads one line at a time, so an address written as
    Ipv4Address::new(
        10, 0, 6, 107,
    )
or as a four-number array split over lines escapes it. This reads each tracked text file whole and reports
"file:line" (the line the opening bracket is on) for every exactly-four-octet array or call, starting in a private
range, that spans more than one line. Never prints the matched text. Run from the root of the tree.

Exit 0: none. Exit 1: findings on stdout. Exit 2: the self-test failed or git is unusable.
`--selftest` runs only the self-test (positive and negative controls).
"""
import re
import subprocess
import sys

EXCLUDE = {
    "Cargo.lock",
    "tools/lan-addr-audit.sh",
    "tools/test-lan-addr-audit.sh",
    "tools/lan-addr-multiline.py",
}
OCT = r"\d{1,3}"
PRIVATE = r"(?:10\s*,\s*%s|192\s*,\s*168|172\s*,\s*(?:1[6-9]|2\d|3[01]))" % OCT
RE = re.compile(r"[\(\[]\s*" + PRIVATE + r"\s*,\s*" + OCT + r"\s*,\s*" + OCT + r"\s*,?\s*[\)\]]")


def findings(text):
    """Line numbers (1-based) of multi-line matches."""
    out = []
    for m in RE.finditer(text):
        if "\n" in m.group(0):
            out.append(text.count("\n", 0, m.start()) + 1)
    return out


def selftest():
    red = [
        "let a = [\n10,\n0,\n6,\n107,\n];",
        "f(\n  192,\n  168, 1,\n 7)",
        "Ipv4Addr::new(\n 172, 20,\n 0, 1);",
    ]
    green = [
        "let a = [10, 0, 6, 107];",                       # one line: the grep half owns it
        "let a = [\n10, 11,\n12, 13, 14, 15, 16, 17,\n];",  # eight numbers
        "let a = [\n192,\n0,\n2,\n107,\n];",              # documentation range
        "let a = [\n172, 15, 0, 1,\n];",                  # below 172.16
        "let a = [\n172, 32, 0, 1,\n];",                  # above 172.31
    ]
    for t in red:
        if findings(t) != [1]:
            return "the pattern misses a multi-line address"
    for t in green:
        if findings(t):
            return "the pattern flags a non-address"
    return None


def main():
    bad = selftest()
    if bad:
        print("audit: " + bad, file=sys.stderr)
        return 2
    if "--selftest" in sys.argv:
        return 0
    r = subprocess.run(["git", "ls-files", "-z"], capture_output=True)
    if r.returncode:
        print("audit: git ls-files failed", file=sys.stderr)
        return 2
    hits = []
    for name in r.stdout.decode("utf-8", "replace").split("\0"):
        if not name or name in EXCLUDE:
            continue
        try:
            data = open(name, "rb").read()
        except OSError:
            continue
        if b"\0" in data:
            continue
        for line in findings(data.decode("utf-8", "replace")):
            hits.append("%s:%d" % (name, line))
    for h in hits:
        print(h)
    return 1 if hits else 0


if __name__ == "__main__":
    sys.exit(main())
