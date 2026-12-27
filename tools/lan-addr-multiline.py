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
import bisect
import re
import subprocess
import sys

EXCLUDE = {
    "Cargo.lock",
    "tools/lan-addr-audit.sh",
    "tools/test-lan-addr-audit.sh",
    "tools/lan-addr-multiline.py",
}
class Ctx:
    """One file read one way: `nest` says whether /* */ comments nest (Rust) or end at the first */ (C, Slint).
    All look-ups are O(log n) (bisect over positions found once) and block ends are memoised, so the whole scan is
    O(n log n) however many unterminated openers a file holds."""

    def __init__(self, t, nest):
        self.t, self.nest, self.n = t, nest, len(t)
        self.nl = [m.start() for m in re.finditer("\n", t)]
        self.close = [m.start() for m in re.finditer(r"(?=\*/)", t)]      # every */ (overlaps counted)
        self.open = [m.start() for m in re.finditer(r"(?=/\*)", t)] if nest else []
        self.memo = {}

    def eol(self, i):
        k = bisect.bisect_left(self.nl, i)
        return self.nl[k] if k < len(self.nl) else self.n

    def block_end(self, i):
        """Index just after the block comment that opens at t[i:i+2]; n if it never closes."""
        if i in self.memo:
            return self.memo[i]
        if not self.nest:
            k = bisect.bisect_left(self.close, i + 2)
            end = self.close[k] + 2 if k < len(self.close) else self.n
            self.memo[i] = end
            return end
        stack, pos = [i], i + 2
        while stack:
            ko = bisect.bisect_left(self.open, pos)
            kc = bisect.bisect_left(self.close, pos)
            o = self.open[ko] if ko < len(self.open) else None
            c = self.close[kc] if kc < len(self.close) else None
            if o is None and c is None:
                for s in stack:
                    self.memo[s] = self.n
                return self.memo[i]
            if c is None or (o is not None and o < c):
                if o in self.memo:
                    pos = self.memo[o]
                else:
                    stack.append(o)
                    pos = o + 2
            else:
                self.memo[stack.pop()] = c + 2
                pos = c + 2
        return self.memo[i]

    def skip(self, i):
        """Index of the next token: white space and comments (// and # to the end of the line, /* block */) are
        skipped. Returns (index, saw_comment). A comment never hides an address."""
        seen = False
        t, n = self.t, self.n
        while i < n:
            c = t[i]
            if c.isspace():
                i += 1
            elif c == "#" or t.startswith("//", i):
                seen = True
                i = self.eol(i)
            elif t.startswith("/*", i):
                seen = True
                i = self.block_end(i)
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


def match_at(x, i):
    """(end, multi) if an exactly-four-number list starting in a private range opens at t[i], else None."""
    t = x.t
    j, c = x.skip(i + 1)
    vals = []
    for k in range(4):
        j, n = number(t, j)
        if n is None:
            return None
        vals.append(n)
        j, c2 = x.skip(j)
        c = c or c2
        if k < 3:
            if j >= len(t) or t[j] != ",":
                return None
            j, c2 = x.skip(j + 1)
            c = c or c2
    if j < len(t) and t[j] == ",":
        j, c2 = x.skip(j + 1)
        c = c or c2
    if j >= len(t) or t[j] not in ")]" or not private(vals[0], vals[1]):
        return None
    k = bisect.bisect_left(x.nl, i)
    return j + 1, (k < len(x.nl) and x.nl[k] <= j) or c


def findings(text):
    """Line numbers (1-based) of multi-line (or commented) matches. The file is read twice, with /* */ nesting
    (Rust) and without (C, Slint), and a match in either counts: a comment that nests in one reading and ends early
    in the other must not hide an address from both."""
    lines = set()
    for nest in (True, False):
        x = Ctx(text, nest)
        for m in re.finditer(r"[\(\[]", text):
            r = match_at(x, m.start())
            if r and r[1]:
                lines.add(bisect.bisect_left(x.nl, m.start()) + 1)
    return sorted(lines)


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
