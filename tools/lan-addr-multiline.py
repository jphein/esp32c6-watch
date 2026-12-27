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
def skip(t, i):
    """Index of the next token: white space and comments (// and # to end of line, /* block */) are skipped.
    Returns (index, saw_comment). A comment never hides an address."""
    seen = False
    n = len(t)
    while i < n:
        c = t[i]
        if c.isspace():
            i += 1
        elif t.startswith("//", i) or c == "#":
            seen = True
            k = t.find("\n", i)
            i = n if k < 0 else k
        elif t.startswith("/*", i):
            seen = True
            k = t.find("*/", i + 2)
            i = n if k < 0 else k + 2
        else:
            break
    return i, seen


def number(t, i):
    k = i
    while k < len(t) and k - i < 4 and t[k].isdigit():
        k += 1
    return (k, int(t[i:k])) if 0 < k - i <= 3 else (i, None)


def private(a, b):
    return a == 10 or (a == 192 and b == 168) or (a == 172 and 16 <= b <= 31)


def match_at(t, i):
    """(end, multi) if an exactly-four-number list starting in a private range opens at t[i], else None."""
    j, c = skip(t, i + 1)
    vals = []
    for k in range(4):
        j, n = number(t, j)
        if n is None:
            return None
        vals.append(n)
        j, c2 = skip(t, j)
        c = c or c2
        if k < 3:
            if j >= len(t) or t[j] != ",":
                return None
            j, c2 = skip(t, j + 1)
            c = c or c2
    if j < len(t) and t[j] == ",":
        j, c2 = skip(t, j + 1)
        c = c or c2
    if j >= len(t) or t[j] not in ")]" or not private(vals[0], vals[1]):
        return None
    return j + 1, ("\n" in t[i:j + 1]) or c


def findings(text):
    """Line numbers (1-based) of multi-line (or commented) matches."""
    out = []
    for m in re.finditer(r"[\(\[]", text):
        r = match_at(text, m.start())
        if r and r[1]:
            out.append(text.count("\n", 0, m.start()) + 1)
    return out


def selftest():
    red = [
        "let a = [\n10,\n0,\n6,\n107,\n];",
        "f(\n  192,\n  168, 1,\n 7)",
        "Ipv4Addr::new(\n 172, 20,\n 0, 1);",
        "let a = [\n10, // net\n0, // vlan\n6,\n107, // host\n];",
        "let a = [\n10, /* a\nb */ 0,\n6, 107,\n];",
        "let a = [\n10,\n#[cfg(any())]\n0, 6, 107,\n];",
        "f(192, // a\n168, 1, 7)",
    ]
    green = [
        "let a = [10, 0, 6, 107];",                       # one line: the grep half owns it
        "let a = [\n10, 11,\n12, 13, 14, 15, 16, 17,\n];",  # eight numbers
        "let a = [\n192,\n0,\n2,\n107,\n];",              # documentation range
        "let a = [\n172, 15, 0, 1,\n];",                  # below 172.16
        "let a = [\n172, 32, 0, 1,\n];",                  # above 172.31
        "let a = [\n192, // a\n0,\n2,\n107,\n];",       # documentation range, commented
        "let a = [\n10, // a\n11, 12, 13, 14, 15, 16, 17,\n];",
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
