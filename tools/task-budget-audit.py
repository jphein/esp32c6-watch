#!/usr/bin/env python3
"""task-budget-audit: the number of Embassy tasks stays within TASK_BUDGET (#65).

esp-rtos is built with the esp-alloc feature, so every task's resources come from the same 198 KiB pool as
the UI models and the network buffers (see #65). On 2026-07-26 one extra task on top of the debug-console
build crashed 4/4 at 4.5-15.1 s, as a jump to address 0x2 that looks like memory corruption, while the
build without it ran 0/4 at 50 s. The real ceiling is a device measurement this scan cannot make; what it
can do is stop the NEXT task being added without somebody looking at that measurement: adding a task means
raising TASK_BUDGET in this file, in the same diff, with the heap numbers in the PR.

What it counts: every `#[embassy_executor::task]` or `#[embassy_executor::task(pool_size = N)]` in src/**/*.rs
that is not inside a `//` comment or a string literal (text in a log string is not code, #142; a string that runs over
several lines is not recognised, so its lines are read as code: the scan then reports more, never fewer) (a pool of N counts N), whatever `#[cfg(..)]` gates it. That is an UPPER
bound on any one build, deliberately: no build here has every feature, and the budget is set to the sum.
Fail closed (exit 2, with each line): a line that names the task attribute in a form the counter cannot read
(an import of `task`, an alias on any code line (`task as t`, whatever import group it sits in), a leading `::`, a spaced path, `cfg_attr`, a cfg and the attribute on one line,
arguments split across lines) or a `pool_size` that is not a literal. A task declared that way would be
counted as 0 and pass quietly; use the plain one-line form instead, or teach this file the new one.

TASK_BUDGET is a SUM across `#[cfg]` gates, not a per-build count: it catches any net addition, but not a task
moved from one feature's build into another (the sum stays the same while one build grows). A per-feature-set
count would need the cfg evaluated, which a text scan cannot do.

Named limit: `task` and its `as t,` split over two lines (rustfmt never produces it) is not read.

What it does NOT read: `spawner.spawn` call sites (a task function never spawned costs nothing but is still
counted), macro-generated tasks, and tasks in crates/ (host-testable crates have no executor).

Exit 0: within budget. Exit 1: over (prints each task). Exit 2: the scan could not do its job (no src/, or
the positive control failed: it must find `net_stack_task`). `--selftest` runs the rows and exits.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TASK_BUDGET = 7  # 7 `#[embassy_executor::task]` fns on 1636de5 (2026-12-26); raise only with heap numbers

ATTR = re.compile(r"^\s*#\[embassy_executor::task(?:\((?P<args>[^)]*)\))?\]")
POOL = re.compile(r"pool_size\s*=\s*(\d+)")
FN = re.compile(r"\bfn\s+(?P<name>[A-Za-z_][A-Za-z0-9_]*)")


def tasks_in(text):
    """[(name, pool)] for each task attribute, name read from the next `fn` line."""
    out = []
    lines = text.splitlines()
    for i, line in enumerate(lines):
        m = ATTR.match(line)
        if not m:
            continue
        pool = POOL.search(m.group("args") or "")
        n = int(pool.group(1)) if pool else 1
        name = "?"
        for nxt in lines[i + 1 : i + 6]:
            f = FN.search(nxt)
            if f:
                name = f.group("name")
                break
        out.append((name, n))
    return out


# a line that names the task attribute some way ATTR does not parse: an import of it, an alias, a leading
# `::`, a spaced path, a cfg_attr, a cfg and the attribute on one line, arguments split across lines
NAMES_TASK = re.compile(r"\bembassy_executor\b[^;]*\btask\b|#\[\s*(?:::\s*)?(?:\w+\s*::\s*)*task\b")
POOL_LITERAL = re.compile(r"^\s*pool_size\s*=\s*\d+\s*$")


def code_part(line):
    """The line's code: up to the first `//` that is not inside a string, string contents removed.

    Text inside a string literal is not code (#142): a log line may say `embassy_executor::task` or `task as t`.
    A string that does not end on the same line (a multi-line string) is NOT stripped, so what follows its
    opening quote stays read as code: more lines reported, never fewer. A char literal is skipped so that `'"'`
    does not open a string; a lifetime (`'a`) is left alone.
    """
    out = []
    i, n = 0, len(line)
    while i < n:
        c = line[i]
        if line.startswith("//", i):
            break
        if c == "'":
            if i + 2 < n and line[i + 1] != "\\" and line[i + 2] == "'":
                out.append(line[i : i + 3])
                i += 3
                continue
            if i + 1 < n and line[i + 1] == "\\":
                end = line.find("'", i + 3)
                if end != -1:
                    out.append(line[i : end + 1])
                    i = end + 1
                    continue
        elif c == "r":  # also the r of br"..": no identifier is followed by a quote or by #"
            j = i + 1
            while j < n and line[j] == "#":
                j += 1
            if j < n and line[j] == '"':
                close = '"' + "#" * (j - i - 1)
                end = line.find(close, j + 1)
                if end != -1:
                    out.append(line[i : j + 1] + close)
                    i = end + len(close)
                    continue
        elif c == '"':
            k = i + 1
            while k < n and line[k] != '"':
                k += 2 if line[k] == "\\" else 1
            if k < n:
                out.append('""')
                i = k + 1
                continue
        out.append(c)
        i += 1
    return "".join(out)


# `task as <ident>` on any code line: an alias of the attribute inside a (multi-line, nested, renamed or
# crate-root) import group, where the line names no `embassy_executor`. Read per line, so no block parsing
# can stop early. A `task` and its `as t,` split over two lines is a named limit (rustfmt never produces it).
TASK_ALIAS = re.compile(r"\btask\s+as\s+\w+")


def unparsed_in(text):
    """[(line number, line)] for each line that declares or names a task in a form this scan cannot count.

    A miss must be loud: the audit exists so that a task cannot be added quietly, and a form it does not read
    is exactly a quiet way (#65 r1).
    """
    out = []
    for no, raw in enumerate(text.splitlines(), 1):
        line = code_part(raw)
        m = ATTR.match(line)
        if m:
            args = m.group("args") or ""
            if "pool_size" in args and not all(POOL_LITERAL.match(a) for a in args.split(",") if "pool_size" in a):
                out.append((no, raw.strip()))
        elif NAMES_TASK.search(line) or TASK_ALIAS.search(line):
            out.append((no, raw.strip()))
    return sorted(out)


def scan(root):
    found = []
    for p in sorted((root / "src").rglob("*.rs")):
        for name, n in tasks_in(p.read_text(errors="replace")):
            found.append((str(p.relative_to(root)), name, n))
    return found


SELFTEST_ROWS = [
    ("one task", "#[embassy_executor::task]\nasync fn a() {}\n", [("a", 1)]),
    ("a pool counts its size", "#[embassy_executor::task(pool_size = 3)]\npub async fn b() {}\n", [("b", 3)]),
    ("a cfg-gated task still counts", '#[cfg(feature = "x")]\n#[embassy_executor::task]\nasync fn c() {}\n', [("c", 1)]),
    ("a commented-out attribute does not", "// #[embassy_executor::task]\nasync fn d() {}\n", []),
    ("an indented attribute counts", "    #[embassy_executor::task]\n    async fn e() {}\n", [("e", 1)]),
    ("the name comes from the next fn line, past a doc line", "#[embassy_executor::task]\n/// doc\nasync fn f() {}\n", [("f", 1)]),
    ("other embassy attributes do not count", "#[embassy_executor::main]\nasync fn g() {}\n", []),
    ("two tasks", "#[embassy_executor::task]\nasync fn h() {}\n#[embassy_executor::task]\nasync fn i() {}\n", [("h", 1), ("i", 1)]),
]


UNPARSED_ROWS = [
    # (label, text, how many lines must be reported)
    ("use embassy_executor::task, then a bare #[task]", "use embassy_executor::task;\n#[task]\nasync fn a() {}\n", 2),
    ("an import list that names task", "use embassy_executor::{task, Spawner};\n", 1),
    ("an aliased import", "use embassy_executor::task as t;\n#[t]\nasync fn a() {}\n", 1),
    ("a leading :: path", "#[::embassy_executor::task]\nasync fn a() {}\n", 1),
    ("a spaced path", "#[embassy_executor :: task]\nasync fn a() {}\n", 1),
    ("cfg_attr naming the task attribute", '#[cfg_attr(feature = "x", embassy_executor::task)]\nasync fn a() {}\n', 1),
    ("a cfg and the attribute on one line", '#[cfg(feature = "x")] #[embassy_executor::task]\nasync fn a() {}\n', 1),
    ("arguments split across lines", "#[embassy_executor::task(\n    pool_size = 2\n)]\nasync fn a() {}\n", 1),
    ("a pool_size that is not a literal", "#[embassy_executor::task(pool_size = POOL)]\nasync fn a() {}\n", 1),
    # negative controls: the forms that are parsed, and prose, are NOT reported
    ("the plain form", "#[embassy_executor::task]\nasync fn a() {}\n", 0),
    ("a literal pool", "#[embassy_executor::task(pool_size = 3)]\nasync fn a() {}\n", 0),
    ("a // comment that names the attribute", "// the #[embassy_executor::task] is below\nfn x() {}\n", 0),
    ("a /// doc line that names it", "/// uses embassy_executor::task\nfn x() {}\n", 0),
    ("an unrelated embassy_executor import", "use embassy_executor::Spawner;\n", 0),
    # an alias inside a multi-line import block: the line holding `task as x` names no `embassy_executor`
    ("task aliased inside a multi-line import block", "use embassy_executor::{\n    Spawner,\n    task as t,\n};\n#[t]\nasync fn a() {}\n", 1),
    ("the alias line is the one reported", "use embassy_executor::{\n    task as t,\n};\n", 1),
    ("an alias after other names in the block, on one inner line", "use embassy_executor::{\n    Spawner, task as spawn_task,\n};\n", 1),
    ("a spaced alias", "use embassy_executor::{\n    task  as  t,\n};\n", 1),
    ("a plain multi-line import without task is not reported", "use embassy_executor::{\n    Spawner,\n    Executor,\n};\n", 0),
    ("an alias of something else in the block is not reported", "use embassy_executor::{\n    Spawner as S,\n};\n", 0),
    ("task as in a comment inside the block is not reported", "use embassy_executor::{\n    // task as t was the old name\n    Spawner,\n};\n", 0),
    ("another crate's block without a task alias is not reported", "use other::{\n    Spawner,\n    Thing as t,\n};\n", 0),
    # one row per shape the block pattern missed (it stopped at the first `}`): the line rule stands alone
    ("a nested group before the alias", "use embassy_executor::{\n    foo::{bar},\n    task as t,\n};\n", 1),
    ("a nested group after the alias", "use embassy_executor::{\n    task as t,\n    foo::{bar},\n};\n", 1),
    ("a leading :: on the crate", "use ::embassy_executor::{\n    task as t,\n};\n", 1),
    ("a block comment holding a } before the alias", "use embassy_executor::{\n    /* } */\n    task as t,\n};\n", 1),
    ("a crate-root group", "use {\n    embassy_executor::{\n        task as t,\n    },\n};\n", 1),
    ("the crate renamed by extern crate", "extern crate embassy_executor as ee;\nuse ee::{\n    task as t,\n};\n", 1),
    ("an alias on a line of its own, outside any use", "task as t,\n", 1),
    ("a longer identifier that ends in task is not an alias of it", "use other::{\n    subtask as t,\n};\n", 0),
    # string literals are not code (#142): a log text may name the attribute or an alias
    ("a log string that names the attribute", 'println!("[BOOT] embassy_executor::task started");\n', 0),
    ("a log string that holds an alias", 'println!("imported task as t");\n', 0),
    ("a log string that holds the attribute path with a leading ::", 'log::info!("#[::embassy_executor::task]");\n', 0),
    ("a string with an escaped quote hides the text after it", 'println!("a \\" task as t");\n', 0),
    ("a raw string", 'let s = r"task as t";\n', 0),
    ("a raw string with hashes and a quote inside", 'let s = r#"a " task as t"#;\n', 0),
    ("code after a string on the same line is still read", 'println!("x"); use embassy_executor::{task, Spawner};\n', 1),
    ("a // inside a string does not start a comment", 'let u = "http://x"; use embassy_executor::{task, Spawner};\n', 1),
    ("a quote char literal does not open a string", "let q = '\"'; use embassy_executor::{task, Spawner};\n", 1),
    ("an escaped quote char literal does not open a string", "let q = '\\\"'; use embassy_executor::{task, Spawner};\n", 1),
    ("an unterminated string keeps the rest as code (a multi-line string is a named limit)", 'foo("abc task as t,\n', 1),
    ("a byte raw string with hashes and a quote inside", 'let s = br#"a " task as t"#;\n', 0),
    ("a quote char literal does not hide the string after it", "let q = '\"'; println!(\"task as t\");\n", 0),
    ("an escaped quote char literal does not hide the string after it", "let q = '\\\"'; println!(\"task as t\");\n", 0),
    ("a lifetime is not a char literal", "fn f<'a>(x: &'a str) { use embassy_executor::{task, Spawner}; }\n", 1),
]


def selftest():
    bad = 0
    for label, text, want in SELFTEST_ROWS:
        got = tasks_in(text)
        if got != want:
            bad += 1
            print(f"SELFTEST FAIL {label}: got {got}, want {want}")
    for label, text, want in UNPARSED_ROWS:
        got = len(unparsed_in(text))
        if got != want:
            bad += 1
            print(f"SELFTEST FAIL unparsed: {label}: reported {got}, want {want}")
    got = unparsed_in("use embassy_executor::{\n    Spawner,\n    task as t,\n};\n")
    if got != [(3, "task as t,")]:
        bad += 1
        print(f"SELFTEST FAIL unparsed: the alias line number and text: got {got}")
    return bad


def scan_unparsed(root):
    out = []
    for p in sorted((root / "src").rglob("*.rs")):
        for no, text in unparsed_in(p.read_text(errors="replace")):
            out.append((str(p.relative_to(root)), no, text))
    return out


def run(root, budget):
    """(exit code, message) for one source tree."""
    if not (root / "src").is_dir():
        return 2, "task-budget-audit: no src/ directory"
    found = scan(root)
    odd = scan_unparsed(root)
    if odd:
        lines = [f"UNPARSED {f}:{no}: {text}" for f, no, text in odd]
        lines.append(
            "task-budget-audit: a task is declared in a form this scan cannot count; use the plain one-line "
            "#[embassy_executor::task] (a literal pool_size) or extend tools/task-budget-audit.py (#65)"
        )
        return 2, "\n".join(lines)
    if not any(name == "net_stack_task" for _, name, _ in found):
        return 2, "task-budget-audit: positive control failed (net_stack_task not found)"
    total = sum(n for _, _, n in found)
    if total > budget:
        lines = [f"TASK {f} {name} x{n}" for f, name, n in found]
        lines.append(f"OVER task budget: {total} tasks > TASK_BUDGET {budget} (raise it in tools/task-budget-audit.py with the heap numbers, #65)")
        return 1, "\n".join(lines)
    return 0, f"task budget: {total} of {budget} tasks"


def tree_selftest():
    """Whole-tree rows on throwaway fixtures: the exit codes and the recursion are what the gate stands on."""
    import tempfile

    bad = 0
    task = "#[embassy_executor::task]\nasync fn {}() {{}}\n"
    with tempfile.TemporaryDirectory() as d:
        r = Path(d)
        (r / "src" / "net").mkdir(parents=True)
        (r / "src" / "main.rs").write_text(task.format("net_stack_task"))
        (r / "src" / "net" / "deep.rs").write_text(task.format("deep_a") + task.format("deep_b"))
        rows = [
            ("a tree at its budget passes, tasks in a subdirectory counted", run(r, 3)[0], 0),
            ("a tree one over its budget fails with 1", run(r, 2)[0], 1),
            ("no src/ is exit 2", run(r / "nowhere", 9)[0], 2),
        ]
        (r / "src" / "net" / "deep.rs").write_text(task.format("deep_a") + "use embassy_executor::task as t;\n")
        rows.append(("a tree with an unparseable task form fails closed (2) even when under budget", run(r, 9)[0], 2))
        (r / "src" / "net" / "deep.rs").write_text("#[embassy_executor::task(pool_size = POOL)]\nasync fn q() {}\n")
        rows.append(("a tree with a non-literal pool_size fails closed (2)", run(r, 9)[0], 2))
        (r / "src" / "main.rs").write_text("fn main() {}\n")
        rows.append(("a tree without net_stack_task fails the positive control (2)", run(r, 9)[0], 2))
    for label, got, want in rows:
        if got != want:
            bad += 1
            print(f"SELFTEST FAIL {label}: exit {got}, want {want}")
    return bad


def main(argv):
    if selftest() or tree_selftest():
        return 2
    if "--selftest" in argv:
        print(f"task-budget-audit: {len(SELFTEST_ROWS)} count rows, {len(UNPARSED_ROWS)} unparsed rows and 6 tree rows pass")
        return 0
    rc, msg = run(ROOT, TASK_BUDGET)
    print(msg, file=sys.stderr if rc == 2 else sys.stdout)
    return rc


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
