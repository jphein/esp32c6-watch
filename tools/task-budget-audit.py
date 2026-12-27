#!/usr/bin/env python3
"""task-budget-audit: the number of Embassy tasks stays within TASK_BUDGET (#65).

esp-rtos is built with the esp-alloc feature, so every task's resources come from the same 198 KiB pool as
the UI models and the network buffers (see #65). On 2026-07-26 one extra task on top of the debug-console
build crashed 4/4 at 4.5-15.1 s, as a jump to address 0x2 that looks like memory corruption, while the
build without it ran 0/4 at 50 s. The real ceiling is a device measurement this scan cannot make; what it
can do is stop the NEXT task being added without somebody looking at that measurement: adding a task means
raising TASK_BUDGET in this file, in the same diff, with the heap numbers in the PR.

What it counts: every `#[embassy_executor::task]` or `#[embassy_executor::task(pool_size = N)]` in src/**/*.rs
that is not inside a `//` comment (a pool of N counts N), whatever `#[cfg(..)]` gates it. That is an UPPER
bound on any one build, deliberately: no build here has every feature, and the budget is set to the sum.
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


def selftest():
    bad = 0
    for label, text, want in SELFTEST_ROWS:
        got = tasks_in(text)
        if got != want:
            bad += 1
            print(f"SELFTEST FAIL {label}: got {got}, want {want}")
    return bad


def run(root, budget):
    """(exit code, message) for one source tree."""
    if not (root / "src").is_dir():
        return 2, "task-budget-audit: no src/ directory"
    found = scan(root)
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
        print(f"task-budget-audit: {len(SELFTEST_ROWS)} line rows and 4 tree rows pass")
        return 0
    rc, msg = run(ROOT, TASK_BUDGET)
    print(msg, file=sys.stderr if rc == 2 else sys.stdout)
    return rc


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
