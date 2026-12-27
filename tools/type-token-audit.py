#!/usr/bin/env python3
"""type-token-audit: a font-size literal that equals a type-scale token must use the token (#28).

ui/slint/theme.slint names the type scale (t-display, t-hero, t-title, t-value, t-body, t-label,
t-caption). A screen that writes `font-size: 22px;` where `Theme.t-value` is 22px drifts the day the
scale moves. Only literals that EQUAL a token's value are findings: a size no token has is a design
question, not drift, and is left alone (adding a token for it is a separate decision: every distinct
font-size embeds its own glyph set in ROM, see the note in theme.slint).

Exit 0: none. Exit 1: prints `UNTOKENED <file>:<line> font-size: <N>px  (use Theme.<token>)` per finding.
Exit 2: the scan could not do its job (no token table, or the positive control failed).
`--selftest` runs the control and exits.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
THEME = ROOT / "ui" / "slint" / "theme.slint"
TOKEN = re.compile(r"out\s+property\s+<length>\s+(t-[a-z]+)\s*:\s*(\d+)px\s*;")
LITERAL = re.compile(r"^(?P<pre>[^/]*?)\bfont-size:\s*(?P<n>\d+)px\s*;")


def tokens(text):
    return {m.group(1): int(m.group(2)) for m in TOKEN.finditer(text)}


def audit(files, table):
    # the first token that has a value wins as the name to suggest (t-display before t-hero)
    by_value = {}
    for name, v in table.items():
        by_value.setdefault(v, name)
    found = []
    for f in files:
        for i, line in enumerate(f.read_text().splitlines(), 1):
            m = LITERAL.match(line)
            if m and int(m.group("n")) in by_value:
                found.append((f, i, int(m.group("n")), by_value[int(m.group("n"))]))
    return found


def main(argv):
    table = tokens(THEME.read_text())
    if len(table) < 5:
        print(f"type-token-audit: only {len(table)} tokens read from {THEME}", file=sys.stderr)
        return 2
    # positive control: a literal that equals a token is found, one that does not is not
    probe = ROOT / "ui" / ".type-token-probe.slint"
    try:
        v = next(iter(table.values()))
        probe.write_text(f"Text {{ font-size: {v}px; }}\nText {{ font-size: 9999px; }}\n")
        got = audit([probe], table)
    finally:
        probe.unlink(missing_ok=True)
    if len(got) != 1:
        print("type-token-audit: positive control failed (the scan cannot see a literal)", file=sys.stderr)
        return 2
    if "--selftest" in argv:
        print("type-token-audit: control ok")
        return 0
    files = [p for p in sorted((ROOT / "ui").rglob("*.slint")) if p != THEME]
    bad = audit(files, table)
    # theme.slint's own components are screens too: judge every line that is not a token definition
    bad += [b for b in audit([THEME], table) if "out property" not in THEME.read_text().splitlines()[b[1] - 1]]
    for f, line, n, name in bad:
        print(f"UNTOKENED {f.relative_to(ROOT)}:{line} font-size: {n}px  (use Theme.{name})")
    print(f"type-token-audit: {len(files) + 1} files, {len(table)} tokens, {len(bad)} untokened")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
