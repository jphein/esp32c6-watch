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


class Edge(unittest.TestCase):
    def test_a_window_of_exactly_the_slowest_latency_still_warns_and_names_it(self):
        w = ws.window_warning(40.0)
        self.assertIsNotNone(w)
        self.assertIn("esp-rtos 0x2 idle variant", w)


class Clock:
    """A fake clock: every read advances one second, so a window of W seconds is W loop checks."""

    def __init__(self):
        self.t = 0.0

    def __call__(self):
        self.t += 1.0
        return self.t


def fake_serial(script, fail_open=False):
    """A stand-in for the serial module: each trial reads `script` (a list of byte lines), then silence."""
    reads = {"n": 0}

    class Port:
        def __init__(self, port, baud, timeout=0):
            if fail_open:
                raise OSError("no such port")
            self.lines = list(script)

        def readline(self):
            reads["n"] += 1
            return self.lines.pop(0) if self.lines else b""

        def close(self):
            pass

    class Mod:
        Serial = Port

    return Mod, reads


def run_main(argv, script, fail_open=False):
    out = []
    mod, reads = fake_serial(script, fail_open)
    code = ws.main(argv, serial_mod=mod, now=Clock(), reset=lambda port: None, out=out.append)
    return code, "\n".join(out), reads["n"]


class Wiring(unittest.TestCase):
    def test_the_default_window_is_what_main_actually_waits(self):
        code, text, reads = run_main(["/dev/x", "1"], [])
        # the clock reads once for t0 and once per loop check, so a 50 s window is 49 reads of silence
        self.assertEqual(reads, 49)
        self.assertEqual(code, 0)
        self.assertNotIn("WARNING", text)

    def test_a_short_window_warns_once_at_the_start(self):
        code, text, _ = run_main(["/dev/x", "1", "12"], [])
        self.assertEqual(text.count("WARNING: a 12 s window"), 1)
        self.assertTrue(text.startswith("WARNING"))
        self.assertEqual(code, 2)
        self.assertIn("INCONCLUSIVE", text)

    def test_main_classifies_the_serial_lines_it_reads(self):
        code, text, _ = run_main(["/dev/x", "1"], [b"boot\n", b"thread 'main' panicked at x\n"])
        self.assertIn("trial 1/1: panic @", text)
        self.assertIn("CRASH RATE: 1/1 = 100%", text)
        self.assertEqual(code, 0)

    def test_an_unopened_port_is_not_a_pass(self):
        code, text, _ = run_main(["/dev/x", "2"], [], fail_open=True)
        self.assertEqual(code, 2)
        self.assertIn("INCONCLUSIVE", text)
        self.assertNotIn("alive", text)

    def test_a_second_boot_banner_inside_the_window_is_a_reboot(self):
        script = [b"ESP-ROM:esp32c6-20220919\n", b"[WIFI] up\n", b"ESP-ROM:esp32c6-20220919\n"]
        code, text, _ = run_main(["/dev/x", "1"], script)
        self.assertIn("trial 1/1: reboot @", text)
        self.assertIn("CRASH RATE: 1/1 = 100%", text)

    def test_one_boot_banner_is_just_the_boot(self):
        code, text, _ = run_main(["/dev/x", "1"], [b"ESP-ROM:esp32c6-20220919\n", b"[WIFI] up\n"])
        self.assertIn("trial 1/1: alive", text)
        self.assertIn("CRASH RATE: 0/1 = 0%", text)


class Generic(unittest.TestCase):
    def test_access_faults_and_exceptions_are_crashes_whatever_their_type(self):
        for line in ("Instruction access fault mepc=0x2", "Store/AMO access fault", "Exception 'Instruction access fault' mepc=0x2"):
            self.assertEqual(ws.classify_line(line), "panic", line)
        self.assertEqual(ws.classify_line("Exception 'Illegal instruction' mepc=0x1"), "panic", "any exception line")
        self.assertEqual(ws.classify_line("Exception 'Load access fault'"), "wifi-panic", "the specific one keeps its class")

    def test_the_specific_signatures_keep_their_classes(self):
        self.assertEqual(ws.classify_line("E ppRxFragmentProc"), "wifi-panic")
        self.assertEqual(ws.classify_line("Checksum failed"), "brick")

    def test_boot_banners_are_counted_per_line(self):
        self.assertEqual(ws.count_banners("ESP-ROM:esp32c6-20220919"), 1)
        self.assertEqual(ws.count_banners("[WIFI] up"), 0)

    def test_a_reboot_counts_toward_the_crash_rate(self):
        code, lines = ws.verdict(["reboot", "alive"], 2, ws.DEFAULT_WATCH_S, "/dev/x")
        self.assertIn("CRASH RATE: 1/2 = 50%", "\n".join(lines))


class Echo(unittest.TestCase):
    """Lines the firmware echoes with UNTRUSTED text in them (src/notify.rs, src/net/ota_http.rs): the text
    can hold any crash phrase or a boot banner and must not score (#143)."""

    PHRASES = [
        "thread 'main' panicked at x",
        "Instruction access fault mepc=0x2",
        "Exception 'Illegal instruction' mepc=0x1",
        "ppRxFragmentProc",
        "Load access fault",
        "Checksum failed",
        "No bootable app",
        "waiting for download",
    ]
    PREFIXES = ["[NOTIFY] rejected (malformed: {})", "[OTA] announce rejected (malformed: {})",
                "[OTA] announce rejected (bad build id: {})", "[OTA] announce rejected (url not http://): {}"]

    def test_no_crash_phrase_scores_inside_an_echo_line(self):
        for pre in self.PREFIXES:
            for phrase in self.PHRASES:
                line = pre.format(phrase)
                self.assertIsNone(ws.classify_line(line), line)

    def test_an_echoed_boot_banner_is_not_a_boot(self):
        self.assertEqual(ws.count_banners("[NOTIFY] rejected (malformed: ESP-ROM:esp32c6 ESP-ROM:esp32c6)"), 0)
        self.assertEqual(ws.count_banners("ESP-ROM:esp32c6-20220919"), 1, "a real banner still counts")

    def test_a_real_fault_line_still_scores(self):
        self.assertEqual(ws.classify_line("Exception 'Instruction access fault' mepc=0x00000002"), "panic")
        self.assertEqual(ws.classify_line("thread 'main' panicked at src/main.rs:1"), "panic")

    def test_an_echo_line_that_is_not_one_of_the_untrusted_ones_is_not_exempt(self):
        # only the prefixes that print outside text are exempt; a crash line that merely mentions OTA is not
        self.assertEqual(ws.classify_line("[OTA] panicked at ota_http.rs"), "panic")
        self.assertEqual(ws.classify_line("[NOTIFY] posted (Ha, 1 unread) then Exception 'x'"), "panic")

    def test_the_exemption_is_a_prefix_not_a_substring(self):
        # a real crash line that merely carries echo text later on the line is still a crash
        self.assertEqual(ws.classify_line("Exception 'x' mepc=0x2 after [NOTIFY] rejected (malformed: y)"), "panic")
        self.assertEqual(ws.count_banners("ESP-ROM:esp32c6 then [OTA] announce rejected (bad build id: z)"), 1)

    def test_the_say_and_scry_echoes_do_not_score_either(self):
        # src/main.rs: println!("[SAY] from {}: {}", peer, text); src/net/scry_client.rs: "[SCRY] tap refused: {}"
        for pre in ("[SAY] from node7: {}", "[SCRY] tap refused: {}"):
            for phrase in self.PHRASES:
                line = pre.format(phrase)
                self.assertIsNone(ws.classify_line(line), line)
        self.assertEqual(ws.count_banners("[SAY] from node7: ESP-ROM:esp32c6"), 0)
        self.assertEqual(ws.count_banners("[SCRY] tap refused: ESP-ROM:esp32c6"), 0)

    def test_a_say_or_scry_line_that_is_not_the_echo_still_scores(self):
        self.assertEqual(ws.classify_line("[SAY] panicked at say.rs"), "panic", "no 'from ' after [SAY]")
        self.assertEqual(ws.classify_line("[SCRY] tap ok then Exception 'x' mepc=0x2"), "panic", "not the refusal echo")
        self.assertEqual(ws.classify_line("[SCRY] tap refused Exception 'x' mepc=0x2"), "panic", "no colon after refused")

    def test_an_indented_echo_line_is_still_an_echo(self):
        # a serial capture can lead a line with blanks; the exemption reads past them
        self.assertIsNone(ws.classify_line("   [NOTIFY] rejected (malformed: panicked)"))
        self.assertIsNone(ws.classify_line("\t[SAY] from node7: access fault"))
        self.assertEqual(ws.count_banners("  [OTA] announce rejected (malformed: ESP-ROM:esp32c6)"), 0)

    def test_a_prefix_without_its_open_paren_is_not_an_echo(self):
        # the firmware prints "rejected (" and "announce rejected (": the paren is part of what is exempt
        self.assertEqual(ws.classify_line("[NOTIFY] rejected Exception 'x' mepc=0x2"), "panic")
        self.assertEqual(ws.classify_line("[OTA] announce rejected Exception 'x' mepc=0x2"), "panic")

    def test_the_summoned_echo_does_not_score(self):
        # src/apps/scry_kiosk.rs: println!("[SCRY] {} -> {} (summoned)", uid, host); the host comes from the server's
        # reply, bounded to 24 bytes (scry-proto HOST_CAP) and otherwise unchecked, so "access fault" (12 B) fits
        for phrase in self.PHRASES:
            line = "[SCRY] 04a1b2c3 -> %s (summoned)" % phrase
            self.assertIsNone(ws.classify_line(line), line)
            self.assertIsNone(ws.classify_line(line + "\r\n"), "with the line ending")
        self.assertEqual(ws.count_banners("[SCRY] 04a1b2c3 -> ESP-ROM:esp32c6 (summoned)"), 0)
        self.assertIsNone(ws.classify_line("   [SCRY] 04a1b2c3 -> panicked (summoned)"), "indented")

    def test_a_scry_line_that_is_not_the_whole_summoned_echo_still_scores(self):
        self.assertEqual(ws.classify_line("[SCRY] 04a1b2c3 -> host Exception 'x' mepc=0x2"), "panic", "no (summoned) end")
        self.assertEqual(ws.classify_line("Exception 'x' mepc=0x2 [SCRY] 04a1b2c3 -> host (summoned)"), "panic", "not at the start")
        self.assertEqual(ws.classify_line("[SCRY] -> host panicked (summoned)"), "panic", "no uid")
        self.assertEqual(ws.classify_line("[SCRY] 04a1b2c3 panicked (summoned)"), "panic", "no arrow")

    def test_fault_text_after_the_summoned_echo_still_scores(self):
        # the whole line must be the echo: text after "(summoned)" is a different line glued on, or a crash
        self.assertEqual(ws.classify_line("[SCRY] 04a1b2c3 -> host (summoned) Exception 'x' mepc=0x2"), "panic")
        self.assertEqual(ws.classify_line("[SCRY] 04a1b2c3 -> host (summoned)\rException 'x' mepc=0x2"), "panic", "after a CR")
        self.assertEqual(ws.classify_line("[SCRY] 04a1b2c3 -> host (summoned)\npanicked at x"), "panic", "after an LF")

    def test_a_uid_with_a_space_is_not_the_firmwares_echo(self):
        # the uid is one token (hex); a space in it means this is not the line the firmware prints
        self.assertEqual(ws.classify_line("[SCRY] 04a1 b2c3 -> panicked (summoned)"), "panic")

    def test_boots_in_the_trial_line_does_not_count_an_echoed_banner(self):
        script = [b"[NOTIFY] rejected (malformed: ESP-ROM:esp32c6 ESP-ROM:esp32c6)\n", b"ESP-ROM:esp32c6-20220919\n", b"[WIFI] up\n"]
        code, text, _ = run_main(["/dev/x", "1"], script)
        self.assertIn("(boots=1)", text)
        self.assertIn("trial 1/1: alive", text)

    def test_boots_counts_each_real_banner_on_a_trial_that_ended_in_a_crash(self):
        script = [b"ESP-ROM:esp32c6-20220919\n", b"[WIFI] up\n", b"thread 'main' panicked at x\n"]
        code, text, _ = run_main(["/dev/x", "1"], script)
        self.assertIn("panic @", text)
        self.assertIn("(boots=1)", text)

    def test_a_banner_on_a_line_that_is_also_a_crash_still_counts_as_a_boot(self):
        code, text, _ = run_main(["/dev/x", "1"], [b"ESP-ROM:esp32c6-20220919 then thread 'main' panicked at x\n"])
        self.assertIn("panic @", text)
        self.assertIn("(boots=1)", text)

    def test_an_ota_get_url_echo_is_not_a_crash_or_a_boot(self):
        # src/net/ota_http.rs prints the announced url (and url + ".manifest") raw: "[OTA] GET <url>"
        for line in ("[OTA] GET http://h/ESP-ROM:esp32c6 (signed manifest)", "[OTA] GET http://h/ESP-ROM:esp32c6",
                     "[OTA] GET http://h/\\nESP-ROM:esp32c6", "[OTA] GET http://h/panicked at x"):
            self.assertIsNone(ws.classify_line(line), line)
            self.assertEqual(ws.count_banners(line), 0, line)

    def test_an_ota_get_url_with_a_banner_leaves_the_trial_alive_in_main(self):
        script = [b"ESP-ROM:esp32c6-20220919\n", b"[OTA] GET http://h/ESP-ROM:esp32c6 (signed manifest)\n",
                  b"[OTA] GET http://h/\\nESP-ROM:esp32c6\n"]
        code, text, _ = run_main(["/dev/x", "1"], script)
        self.assertIn("alive (boots=1)", text)

    def test_ota_get_without_the_exact_prefix_still_scores(self):
        self.assertEqual(ws.classify_line("[OTA] GETx http://h/ Exception 'x' mepc=0x2"), "panic")
        self.assertEqual(ws.count_banners("[OTA] GE ESP-ROM:esp32c6"), 1)

    def test_a_real_reboot_trial_reports_boots_2(self):
        script = [b"ESP-ROM:esp32c6-20220919\n", b"[WIFI] up\n", b"ESP-ROM:esp32c6-20220919\n"]
        code, text, _ = run_main(["/dev/x", "1"], script)
        self.assertIn("reboot @", text)
        self.assertIn("(boots=2)", text)

    def test_two_real_banners_on_one_line_count_two(self):
        self.assertEqual(ws.count_banners("ESP-ROM:esp32c6 ESP-ROM:esp32c6"), 2)
        code, text, _ = run_main(["/dev/x", "1"], [b"ESP-ROM:esp32c6 ESP-ROM:esp32c6\n"])
        self.assertIn("reboot @", text)
        self.assertIn("(boots=2)", text)

    def test_the_real_summoned_line_is_not_a_crash_in_main(self):
        code, text, _ = run_main(["/dev/x", "1"], [b"[SCRY] 04a1b2c3 -> routerhost (summoned)\n"])
        self.assertIn("trial 1/1: alive", text)

    def test_main_does_not_score_an_echoed_crash_phrase(self):
        script = [b"[NOTIFY] rejected (malformed: panicked Exception 'x' access fault)\n",
                  b"[OTA] announce rejected (malformed: ESP-ROM:esp32c6)\n",
                  b"ESP-ROM:esp32c6-20220919\n"]
        code, text, _ = run_main(["/dev/x", "1"], script)
        self.assertIn("trial 1/1: alive", text)
        self.assertIn("CRASH RATE: 0/1 = 0%", text)

    def test_main_still_scores_a_real_fault_after_an_echo_line(self):
        script = [b"[NOTIFY] rejected (malformed: hello)\n", b"Exception 'Instruction access fault' mepc=0x2\n"]
        code, text, _ = run_main(["/dev/x", "1"], script)
        self.assertIn("trial 1/1: panic @", text)


if __name__ == "__main__":
    unittest.main()
