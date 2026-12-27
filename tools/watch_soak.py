#!/usr/bin/env python3
# tools/watch_soak.py — stability harness (born fighting the #61 WiFi crash loop).
# Resets a watch N times, classifies each boot (wifi-panic/brick/download/alive),
# reports crash-rate + time-to-crash. The loop's measurement gate: 0% = stable.
# Companion to watchctl; `watchctl soak` wraps this (follow-up).
# Stability probe: reset a watch N times, classify each boot outcome, report a
# crash rate + time-to-crash. The measurement harness for the WiFi-crash loop.
# Usage: watch_soak.py <port> <trials> <watch_seconds_per_trial>
#
# WINDOW LENGTH IS LOAD-BEARING (#65). The window must exceed the failure's
# latency or this harness reports "0% crash = stable" on firmware that crashes
# 100% of the time. Real latencies measured on this fleet:
#   #61 WiFi ppRxFragmentProc  ~2.2 s   (the 12 s default was born here — fine)
#   esp-rtos 0x2 task fault    4.5-15 s (12 s caught SOME boots, missed others)
#   same fault, idle variant   ~30-40 s (after NTP/weather/burst -> mesh handoff)
# A 12 s window scored a 4/4-panic build as 0/4 stable during the 2026-07-26
# investigation. Default is now 50 s to clear the slowest known signature; only
# shorten it deliberately, for a bug whose latency you have already measured.
import sys, time, subprocess
from collections import Counter

# Measured failure latencies on this fleet (seconds, the slowest of each signature); the table the header
# comment above describes. DEFAULT_WATCH_S must clear the slowest (tools/test_watch_soak.py pins it).
KNOWN_LATENCY_S = {
    "wifi ppRxFragmentProc": 2.2,
    "esp-rtos 0x2 task fault": 15.0,
    "esp-rtos 0x2 idle variant": 40.0,
}
DEFAULT_WATCH_S = 50.0
ESPFLASH = "/home/jp/.cargo/bin/espflash"


def window_warning(watch_s):
    """None when the window clears every known latency, else the sentence naming what it can miss."""
    slowest = max(KNOWN_LATENCY_S.values())
    if watch_s > slowest:
        return None
    missed = ", ".join(f"{k} (~{v:g} s)" for k, v in KNOWN_LATENCY_S.items() if v >= watch_s)
    return (f"WARNING: a {watch_s:g} s window is not longer than the slowest known failure ({slowest:g} s); "
            f"it can miss: {missed}")


def classify_line(s):
    """The outcome one serial line announces, or None for an ordinary line."""
    if "ppRxFragmentProc" in s or "Load access fault" in s:
        return "wifi-panic"
    if "panicked" in s:
        return "panic"
    if "Checksum failed" in s or "No bootable" in s:
        return "brick"
    if "waiting for download" in s:
        return "download-mode"
    return None


def verdict(outcomes, trials, watch_s, port):
    """(exit code, lines) for a finished run."""
    c = Counter(outcomes)
    lines = ["=== summary ==="]
    for k, v in c.most_common():
        lines.append(f"  {k}: {v}/{trials}")
    crashes = c.get("wifi-panic", 0) + c.get("panic", 0) + c.get("brick", 0) + c.get("download-mode", 0)
    # A trial that never opened the port OBSERVED NOTHING. Counting it as a
    # non-crash reported "0% = stable" for a watch that was physically unplugged
    # (seen 2026-07-26: 3/3 noport -> "0% stable"). Absence of evidence is not
    # evidence of stability, so noport makes the whole run INCONCLUSIVE: the same
    # false-negative class as a soak window shorter than the failure latency (#65).
    noport = c.get("noport", 0)
    observed = trials - noport
    if observed == 0:
        lines.append(f"INCONCLUSIVE: 0/{trials} trials observed the device "
                     f"(port never opened: unplugged? held by another process?)")
        return 2, lines
    lines.append(f"CRASH RATE: {crashes}/{observed} = {100*crashes/observed:.0f}%"
                 + (f"  [{noport} trial(s) NOT OBSERVED - excluded]" if noport else ""))
    if noport:
        lines.append(f"WARNING: {noport}/{trials} trials could not open {port}; "
                     f"this run is partial, not a clean pass.")
        return 2, lines
    warn = window_warning(watch_s)
    if crashes == 0 and warn:
        lines.append(warn)
        lines.append("INCONCLUSIVE: no crash seen in a window shorter than a known failure's latency; "
                     "that is not a stability result (#65).")
        return 2, lines
    return 0, lines


def main(argv):
    try:
        import serial
    except Exception:
        print("pyserial required")
        return 2
    port = argv[0] if len(argv) > 0 else "/dev/ttyACM3"
    trials = int(argv[1]) if len(argv) > 1 else 5
    watch_s = float(argv[2]) if len(argv) > 2 else DEFAULT_WATCH_S
    warn = window_warning(watch_s)
    if warn:
        print(warn)
    outcomes = []
    for i in range(trials):
        try:
            p = serial.Serial(port, 115200, timeout=0.2)
        except Exception as e:
            print(f"trial {i}: port open failed ({e})")
            outcomes.append("noport")
            continue
        subprocess.run([ESPFLASH, "reset", "--port", port], capture_output=True, timeout=30)
        t0 = time.time()
        buf = b""
        outcome = "alive"
        t_event = None
        while time.time() - t0 < watch_s:
            ln = p.readline()
            if not ln:
                continue
            buf += ln
            hit = classify_line(ln.decode(errors="replace"))
            if hit:
                outcome = hit
                t_event = time.time() - t0
                break
        p.close()
        # count boot banners = reboots within the window
        reboots = buf.count(b"ESP-ROM:esp32c6")
        tag = f"{outcome}" + (f" @{t_event:.1f}s" if t_event else "") + f" (boots={reboots})"
        print(f"trial {i+1}/{trials}: {tag}")
        outcomes.append(outcome)
    code, lines = verdict(outcomes, trials, watch_s, port)
    print("\n".join(lines))
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
