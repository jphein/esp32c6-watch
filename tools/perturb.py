#!/usr/bin/env python3
"""perturb.py <target> <suite> <mutants.json>: apply each mutant to <target> (paths relative to the repo root), run <suite>,
and say whether it went red. Mutants are [name, old text, new text] in tools/perturb/*.json: the first occurrence of
`old` is replaced, and it must occur exactly once (NOT APPLIED when absent, NOT UNIQUE when it occurs more often;
both test nothing). A mutant is RED only when the suite exits 1 with at least one FAIL row; one that leaves the suite
green SURVIVED, and one that makes the suite stop or crash without a FAIL row BROKE. The target is put back at the end. Exit 0 only when every mutant is red.
By hand, never under CI or preflight: it rewrites the tracked target while it runs."""
import json, os, subprocess, sys

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
target = os.path.join(root, sys.argv[1])
suite = os.path.join(root, sys.argv[2])
mutants = json.load(open(sys.argv[3]))
orig = open(target).read()
bad = 0
try:
    for name, old, new in mutants:
        n = orig.count(old)
        if n != 1:
            # absent tests nothing; more than one place means the mutant may not hit the line it names
            print("NOT APPLIED" if n == 0 else "NOT UNIQUE (%d places)" % n, name)
            bad += 1
            continue
        open(target, "w").write(orig.replace(old, new, 1))
        r = subprocess.run([suite], capture_output=True, text=True, cwd=root)
        fails = [l for l in r.stdout.splitlines() if l.startswith("FAIL")]
        # red only when a row failed: a suite that stops on its own (rc 2, no FAIL row) or crashes has checked
        # nothing, so the mutant is BROKE, not killed
        red = r.returncode == 1 and bool(fails)
        verdict = "RED" if red else ("SURVIVED" if r.returncode == 0 else "BROKE")
        if not red:
            bad += 1
        print("%-14s %s  (rc=%d, %d rows red)" % (verdict, name, r.returncode, len(fails)))
finally:
    open(target, "w").write(orig)
print("restored:", open(target).read() == orig, "not red:", bad)
sys.exit(1 if bad else 0)
