#!/usr/bin/env python3
"""type-token-audit: a font-size literal that equals a type-scale token must use the token (#28).

ui/slint/theme.slint names the type scale (t-display, t-hero, t-title, t-value, t-body, t-label,
t-caption). A screen that writes `font-size: 22px;` where `Theme.t-value` is 22px drifts the day the
scale moves. Only literals that EQUAL a token's value are findings: a size no token has is a design
question, not drift, and is left alone (adding a token for it is a separate decision: every distinct
font-size embeds its own glyph set in ROM, see the note in theme.slint).

What it reads: every `font-size: <N>px` on a line, wherever on the line it is, after cutting the line at
the first `//` that is outside a string (so a `/` division earlier on the line does not hide it).
What it does NOT read, on purpose: a ternary (`font-size: c ? 13px : 14px;`) and any other expression
(`font-size: Npx * 2`), a size already written as a token, and `/* ... */` block comments (none in ui/).
Those are design questions or absent, not drift this scan can judge by a literal's value.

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
# `font-size: <N>px` closed by `;` or by the `}` of a one-line element (Slint allows the last `;` to go)
LITERAL = re.compile(r"\bfont-size:\s*(?P<n>\d+)px\s*(?=[;}])")


def tokens(text):
    return {m.group(1): int(m.group(2)) for m in TOKEN.finditer(text)}


def code_part(line):
    """The line up to the first `//` that is outside a double-quoted string (escapes honoured)."""
    in_str = False
    i = 0
    while i < len(line):
        c = line[i]
        if in_str:
            if c == "\\":
                i += 1
            elif c == '"':
                in_str = False
        elif c == '"':
            in_str = True
        elif c == "/" and line.startswith("//", i):
            return line[:i]
        i += 1
    return line


def scan_line(line):
    """The `font-size: <N>px` literals on one source line, comments stripped."""
    return [int(m.group("n")) for m in LITERAL.finditer(code_part(line))]


SELFTEST_ROWS = [
    # (line, expected literals found, why)
    ("Text { font-size: 13px; }", [13], "plain"),
    ("Text { x: a / 2; font-size: 13px; }", [13], "a slash earlier on the line (soundlevel.slint's labels)"),
    ("Text { x: a / b / 2; y: c / 4; font-size: 22px; color: d; }", [22], "several slashes earlier"),
    ("// font-size: 13px;", [], "a whole-line comment"),
    ("Text { } // font-size: 13px;", [], "a trailing comment only"),
    ("Text { font-size: 13px; } // font-size: 22px;", [13], "a literal, then a comment naming another"),
    ('Text { text: "a//b"; font-size: 13px; }', [13], "// inside a string is not a comment"),
    ('Text { text: "say \\"//\\" ok"; font-size: 13px; }', [13], "an escaped quote inside the string"),
    ("Text { font-size: 13px }", [13], "no semicolon before the closing brace"),
    ("Text { font-size: 14px; Text { font-size: 22px; } }", [14, 22], "two on one line"),
    ("Text { font-size: cond ? 13px : 14px; }", [], "a ternary is not a literal (documented: not scanned)"),
    ("Text { font-size: Theme.t-caption; }", [], "a token"),
]


def selftest_rows():
    bad = [(ln, want, scan_line(ln), why) for ln, want, why in SELFTEST_ROWS if scan_line(ln) != want]
    bad += [(ln, want, scan_spacing_line(ln), why) for ln, want, why in SPACING_ROWS if scan_spacing_line(ln) != want]
    for ln, want, got, why in bad:
        print(f"type-token-audit: selftest row failed ({why}): {ln!r} wanted {want} got {got}", file=sys.stderr)
    return not bad


def scan_spacing_line(line):
    """STUB (red first)."""
    return []


SPACING_ROWS = [
    # (line, expected (property, N) literals found, why)
    ("VBox { spacing: 8px; }", [("spacing", 8)], "plain"),
    ("alignment: center; spacing: 8px;", [("spacing", 8)], "after another property on the line"),
    ("spacing:8px;", [("spacing", 8)], "no space after the colon"),
    ("Text { spacing: 8px }", [("spacing", 8)], "no semicolon before the closing brace"),
    ("Text { letter-spacing: 4px; }", [], "letter-spacing is a different property (text tracking)"),
    ("Text { letter-spacing: 8px; spacing: 4px; }", [("spacing", 4)], "letter-spacing first, then spacing"),
    ("Text { my-spacing: 8px; }", [], "a hyphenated name that ends in spacing"),
    ("Box { padding: 12px; }", [("padding", 12)], "padding"),
    ("Box { padding-left: 16px; }", [("padding-left", 16)], "a padding side"),
    ("Box { padding-right: 4px; padding-top: 8px; padding-bottom: 12px; }",
     [("padding-right", 4), ("padding-top", 8), ("padding-bottom", 12)], "every padding side"),
    ("Box { spacing: 0px; }", [("spacing", 0)], "zero is read (and has no token)"),
    ("// spacing: 8px;", [], "a whole-line comment"),
    ("Box { } // spacing: 8px;", [], "a trailing comment only"),
    ("Box { spacing: 4px; } // spacing: 8px;", [("spacing", 4)], "a literal, then a comment naming another"),
    ('Box { text: "a//b"; spacing: 8px; }', [("spacing", 8)], "// inside a string is not a comment"),
    ("Box { spacing: Theme.sp2; }", [], "a token"),
    ("Box { spacing: cond ? 4px : 8px; }", [], "a ternary is not a literal (documented: not scanned)"),
    ("Box { spacing: 8px * 2; }", [], "an expression is not a literal"),
    ("Box { spacing: 8px; padding: 12px; }", [("spacing", 8), ("padding", 12)], "two on one line"),
]


def audit(files, table):
    # the first token that has a value wins as the name to suggest (t-display before t-hero)
    by_value = {}
    for name, v in table.items():
        by_value.setdefault(v, name)
    found = []
    for f in files:
        for i, line in enumerate(f.read_text().splitlines(), 1):
            for n in scan_line(line):
                if n in by_value:
                    found.append((f, i, n, by_value[n]))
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
    if not selftest_rows():
        return 2
    if "--selftest" in argv:
        print(f"type-token-audit: control ok, {len(SELFTEST_ROWS)} rows ok")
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
