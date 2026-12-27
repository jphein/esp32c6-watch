#!/usr/bin/env python3
"""Host tests for tools/watch_soak.py's pure parts (#65 item 5): no device, no pyserial.

A soak window shorter than the failure's latency reports "0% crash = stable" on firmware that crashes every
boot. These rows pin the default, the latency table the default comes from, the line classifier and the
verdict, so the false negative cannot come back by a quiet edit.
Run: python3 -I tools/test_watch_soak.py
"""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import watch_soak as ws  # noqa: E402


class Window(unittest.TestCase):
    def test_default_window_clears_the_slowest_known_failure(self):
        self.assertGreater(ws.DEFAULT_WATCH_S, max(ws.KNOWN_LATENCY_S.values()))

    def test_latency_table_keeps_the_measured_signatures(self):
        self.assertEqual(ws.KNOWN_LATENCY_S["wifi ppRxFragmentProc"], 2.2)
        self.assertEqual(ws.KNOWN_LATENCY_S["esp-rtos 0x2 task fault"], 15.0)
        self.assertEqual(ws.KNOWN_LATENCY_S["esp-rtos 0x2 idle variant"], 40.0)

    def test_a_short_window_is_flagged_with_the_latency_it_misses(self):
        w = ws.window_warning(12.0)
        self.assertIsNotNone(w)
        self.assertIn("40", w)
        self.assertIn("12", w)

    def test_the_default_window_raises_no_warning(self):
        self.assertIsNone(ws.window_warning(ws.DEFAULT_WATCH_S))
        self.assertIsNone(ws.window_warning(40.0 + 0.001))


class Classify(unittest.TestCase):
    def test_signatures(self):
        self.assertEqual(ws.classify_line("E ppRxFragmentProc blah"), "wifi-panic")
        self.assertEqual(ws.classify_line("Load access fault"), "wifi-panic")
        self.assertEqual(ws.classify_line("thread 'main' panicked at"), "panic")
        self.assertEqual(ws.classify_line("Checksum failed"), "brick")
        self.assertEqual(ws.classify_line("No bootable app"), "brick")
        self.assertEqual(ws.classify_line("waiting for download"), "download-mode")

    def test_an_ordinary_line_is_not_an_event(self):
        self.assertIsNone(ws.classify_line("[WIFI] connected"))


class Verdict(unittest.TestCase):
    def test_all_alive_in_a_long_window_is_a_clean_pass(self):
        code, lines = ws.verdict(["alive"] * 4, 4, ws.DEFAULT_WATCH_S, "/dev/x")
        self.assertEqual(code, 0)
        self.assertIn("CRASH RATE: 0/4 = 0%", "\n".join(lines))

    def test_zero_crashes_in_a_short_window_is_not_a_pass(self):
        code, lines = ws.verdict(["alive"] * 4, 4, 12.0, "/dev/x")
        self.assertEqual(code, 2)
        self.assertIn("INCONCLUSIVE", "\n".join(lines))

    def test_a_crash_in_a_short_window_still_counts_as_a_crash(self):
        code, lines = ws.verdict(["panic", "alive"], 2, 12.0, "/dev/x")
        self.assertEqual(code, 0)
        self.assertIn("CRASH RATE: 1/2 = 50%", "\n".join(lines))

    def test_every_crash_outcome_counts_toward_the_rate(self):
        code, lines = ws.verdict(["wifi-panic", "panic", "brick", "download-mode", "alive"], 5, ws.DEFAULT_WATCH_S, "/dev/x")
        self.assertEqual(code, 0)
        self.assertIn("CRASH RATE: 4/5 = 80%", "\n".join(lines))

    def test_unobserved_trials_are_never_a_pass(self):
        code, _ = ws.verdict(["noport"] * 3, 3, ws.DEFAULT_WATCH_S, "/dev/x")
        self.assertEqual(code, 2)
        code, lines = ws.verdict(["alive", "alive", "noport"], 3, ws.DEFAULT_WATCH_S, "/dev/x")
        self.assertEqual(code, 2)
        self.assertIn("NOT OBSERVED", "\n".join(lines))


if __name__ == "__main__":
    unittest.main()
