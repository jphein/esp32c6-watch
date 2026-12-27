#!/usr/bin/env python3
"""type-token-audit: a font-size, spacing or padding literal that equals a scale token must use the token (#28).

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

The spacing scale is the same rule: ui/slint/theme.slint names sp1..sp6 (4, 8, 12, 16, 22, 30 px). A
`spacing: 8px;` or `padding[-left|-right|-top|-bottom]: 8px;` literal that EQUALS a spacing token's value
must read `Theme.sp2`. A value no token has (0, 2, 3, 5, 6, 10, 11, 14, 18, 20 px today) is an off-grid
design question and is left alone, like an off-scale font size. `letter-spacing` is text tracking, not a gap, and
is never read. A ternary or any other expression is not scanned.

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
# the spacing scale: `out property <length> sp1: 4px;` ... `sp6`
SP_TOKEN = re.compile(r"out\s+property\s+<length>\s+(sp\d+)\s*:\s*(\d+)px\s*;")
# `font-size: <N>px` closed by `;` or by the `}` of a one-line element (Slint allows the last `;` to go)
LITERAL = re.compile(r"\bfont-size:\s*(?P<n>\d+)px\s*(?=[;}])")


def tokens(text):
    return {m.group(1): int(m.group(2)) for m in TOKEN.finditer(text)}


def sp_tokens(text):
    return {m.group(1): int(m.group(2)) for m in SP_TOKEN.finditer(text)}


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


# `spacing: <N>px` and `padding[-side]: <N>px` (the layout gaps). `letter-spacing` is text tracking, a different
# property: the lookbehind keeps a hyphen or a word character from starting the name.
SPACING = re.compile(
    r"(?<![-\w])(?P<prop>spacing|padding(?:-(?:left|right|top|bottom))?)\s*:\s*(?P<n>\d+)px\s*(?=[;}])"
)


def scan_spacing_line(line):
    """[(property, N)] for each `spacing: Npx` / `padding...: Npx` literal on one line, comments stripped."""
    return [(m.group("prop"), int(m.group("n"))) for m in SPACING.finditer(code_part(line))]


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


def audit(files, table, sp_table=None):
    """[(file, line, text, value, token)] for each literal that equals a token's value."""
    # the first token that has a value wins as the name to suggest (t-display before t-hero)
    by_value = {}
    for name, v in table.items():
        by_value.setdefault(v, name)
    sp_by_value = {}
    for name, v in (sp_table or {}).items():
        sp_by_value.setdefault(v, name)
    found = []
    for f in files:
        for i, line in enumerate(f.read_text().splitlines(), 1):
            for n in scan_line(line):
                if n in by_value:
                    found.append((f, i, f"font-size: {n}px", n, by_value[n]))
            for prop, n in scan_spacing_line(line):
                if n in sp_by_value:
                    found.append((f, i, f"{prop}: {n}px", n, sp_by_value[n]))
    return found


def judge(files, table, sp_table, theme):
    """Every finding for the screens in `files` plus `theme`'s own components (its token definitions are skipped)."""
    bad = audit(files, table, sp_table)
    # theme.slint's own components are screens too: judge every line that is not a token definition
    lines = theme.read_text().splitlines()
    bad += [b for b in audit([theme], table, sp_table) if "out property" not in lines[b[1] - 1]]
    return bad


def main(argv):
    table = tokens(THEME.read_text())
    if len(table) < 5:
        print(f"type-token-audit: only {len(table)} tokens read from {THEME}", file=sys.stderr)
        return 2
    sp_table = sp_tokens(THEME.read_text())
    if len(sp_table) < 4:
        print(f"type-token-audit: only {len(sp_table)} spacing tokens read from {THEME}", file=sys.stderr)
        return 2
    # positive control: a literal that equals a token is found, one that does not is not
    probe = ROOT / "ui" / ".type-token-probe.slint"
    probe_theme = ROOT / "ui" / ".type-token-probe-theme.slint"
    try:
        v = next(iter(table.values()))
        w = next(iter(sp_table.values()))
        probe.write_text(
            f"Text {{ font-size: {v}px; }}\nText {{ font-size: 9999px; }}\n"
            f"Box {{ spacing: {w}px; }}\nBox {{ spacing: 9999px; }}\nText {{ letter-spacing: {w}px; }}\n"
        )
        # a stand-in for theme.slint: its token line is skipped, its own component line is judged
        probe_theme.write_text(f"out property <length> sp1: {w}px;\nBox {{ spacing: {w}px; }}\n")
        got = judge([probe], table, sp_table, probe_theme)
    finally:
        probe.unlink(missing_ok=True)
        probe_theme.unlink(missing_ok=True)
    if len(got) != 3:
        print("type-token-audit: positive control failed (the scan cannot see a literal)", file=sys.stderr)
        return 2
    if not selftest_rows():
        return 2
    if "--selftest" in argv:
        print(f"type-token-audit: control ok, {len(SELFTEST_ROWS) + len(SPACING_ROWS)} rows ok")
        return 0
    files = [p for p in sorted((ROOT / "ui").rglob("*.slint")) if p != THEME]
    bad = judge(files, table, sp_table, THEME)
    for f, line, text, n, name in bad:
        print(f"UNTOKENED {f.relative_to(ROOT)}:{line} {text}  (use Theme.{name})")
    print(f"type-token-audit: {len(files) + 1} files, {len(table)} type and {len(sp_table)} spacing tokens, {len(bad)} untokened")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
