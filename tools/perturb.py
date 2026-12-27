#!/usr/bin/env python3
"""perturb.py <target> <suite> <mutants.json>: apply each mutant to <target> (paths relative to the repo root), run <suite>,
and say whether it went red. Mutants are [name, old text, new text] in tools/perturb/*.json: the first occurrence of
`old` is replaced. A mutant whose text is not found is NOT APPLIED and tests nothing; one that leaves the suite green
SURVIVED. The target is put back at the end. Exit 0 only when every mutant is red.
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
        if old not in orig:
            print("NOT APPLIED", name)
            bad += 1
            continue
        open(target, "w").write(orig.replace(old, new, 1))
        r = subprocess.run([suite], capture_output=True, text=True, cwd=root)
        fails = [l for l in r.stdout.splitlines() if l.startswith("FAIL")]
        red = r.returncode in (1, 2) and (fails or r.returncode == 2)
        if not red:
            bad += 1
        print("%-14s %s  (rc=%d, %d rows red)" % ("RED" if red else "SURVIVED", name, r.returncode, len(fails)))
finally:
    open(target, "w").write(orig)
print("restored:", open(target).read() == orig, "not red:", bad)
sys.exit(1 if bad else 0)
