#!/usr/bin/env python3
"""Host tests for tools/image-cred-audit.py (#114). The values below are made up."""
import contextlib
import importlib.util
import io
import os
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("ica", os.path.join(HERE, "image-cred-audit.py"))
ica = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ica)

HOME, OTHER, OTHER_PW = "homenet-main", "othernet-2g", "hunter2-other"
FILLER = b"\x00\x01code \xff" * 20


class T(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.addCleanup(self.d.cleanup)

    def run_audit(self, image, deny_text, allow=(HOME,), extra=()):
        ip = os.path.join(self.d.name, "image.bin")
        dp = os.path.join(self.d.name, "deny.txt")
        open(ip, "wb").write(image)
        open(dp, "wb").write(deny_text if isinstance(deny_text, bytes) else deny_text.encode())
        argv = [ip, "--deny-file", dp]
        for a in allow:
            argv += ["--allow", a]
        argv += list(extra)
        lines = []
        code = ica.main(argv, out=lines.append)
        return code, "\n".join(lines)

    def img(self, *parts):
        return FILLER + b"|".join(p.encode() if isinstance(p, str) else p for p in parts) + FILLER

    DENY = "%s\n%s\n%s\n" % (HOME, OTHER, OTHER_PW)

    def test_an_image_with_only_the_joined_network_is_clean(self):
        code, text = self.run_audit(self.img(HOME), self.DENY)
        self.assertEqual(code, 0, text)
        self.assertIn("clean", text)

    def test_another_listed_network_is_a_leak(self):
        code, text = self.run_audit(self.img(HOME, OTHER), self.DENY)
        self.assertEqual(code, 1, text)
        self.assertIn("line 2", text)

    def test_another_listed_password_is_a_leak(self):
        code, text = self.run_audit(self.img(HOME, OTHER_PW), self.DENY)
        self.assertEqual(code, 1, text)
        self.assertIn("line 3", text)

    def test_a_leak_is_reported_by_line_never_by_value(self):
        code, text = self.run_audit(self.img(HOME, OTHER, OTHER_PW), self.DENY)
        self.assertEqual(code, 1)
        for secret in (OTHER, OTHER_PW, HOME):
            self.assertNotIn(secret, text)

    def test_the_allowed_value_listed_in_the_deny_file_is_not_a_leak(self):
        code, text = self.run_audit(self.img(HOME), self.DENY)
        self.assertEqual(code, 0, text)

    def test_a_deny_entry_inside_the_allowed_value_is_masked(self):
        # "homenet" is a prefix of the joined network's name: it must not count as another network
        code, text = self.run_audit(self.img(HOME), "homenet\nzzzz-other\n")
        self.assertEqual(code, 0, text)
        code, text = self.run_audit(self.img(HOME, "homenet"), "homenet\n")
        self.assertEqual(code, 1, "a second, standalone occurrence still leaks: %s" % text)

    def test_the_joined_value_missing_from_the_image_is_not_a_pass(self):
        code, text = self.run_audit(self.img("nothing here"), self.DENY)
        self.assertEqual(code, 2, text)
        self.assertIn("positive control", text)
        self.assertNotIn(HOME, text)

    def test_an_empty_deny_list_is_not_a_pass(self):
        for body in ("", "\n\n", "# only a comment\n", b"\xef\xbb\xbf\n"):
            code, text = self.run_audit(self.img(HOME), body)
            self.assertEqual(code, 2, repr(body))

    def test_a_missing_file_is_not_a_pass(self):
        lines = []
        code = ica.main([os.path.join(self.d.name, "nope.bin"), "--deny-file", os.path.join(self.d.name, "nope.txt"), "--allow", HOME], out=lines.append)
        self.assertEqual(code, 2)

    def test_at_least_one_allow_is_required(self):
        code, text = self.run_audit(self.img(HOME), self.DENY, allow=())
        self.assertEqual(code, 2, text)

    def test_the_deny_file_tolerates_crlf_bom_blank_lines_and_comments(self):
        body = b"\xef\xbb\xbf# private list\r\n\r\n" + OTHER.encode() + b"\r\n"
        code, text = self.run_audit(self.img(HOME, OTHER), body)
        self.assertEqual(code, 1, text)
        self.assertIn("line 3", text, "the line number counts the comment and blank lines")
        code, text = self.run_audit(self.img(HOME), body)
        self.assertEqual(code, 0, text)

    def test_a_bom_directly_before_the_first_entry_is_not_part_of_it(self):
        code, text = self.run_audit(self.img(HOME, OTHER), b"\xef\xbb\xbf" + OTHER.encode() + b"\n")
        self.assertEqual(code, 1, text)

    def test_an_entry_inside_the_longer_of_two_allowed_values_is_masked(self):
        # the shorter allowed value is also a prefix of the longer one: masking the short one first would
        # leave "2345" standing inside the long one and flag it as another network
        code, text = self.run_audit(self.img("netpass-1", "netpass-12345"), "2345\nnever-in-image\n", allow=("netpass-1", "netpass-12345"))
        self.assertEqual(code, 0, text)

    def test_a_deny_entry_that_is_too_short_to_mean_anything_is_refused(self):
        code, text = self.run_audit(self.img(HOME), "abc\n%s\n" % OTHER)
        self.assertEqual(code, 2, text)
        self.assertIn("line 1", text)

    def test_every_occurrence_is_counted_not_just_the_first(self):
        code, text = self.run_audit(self.img(HOME, OTHER, OTHER), self.DENY)
        self.assertEqual(code, 1)
        self.assertIn("2 occurrences", text)

    def test_a_leak_and_a_second_allowed_value_together(self):
        code, text = self.run_audit(self.img(HOME, "homepass-1", OTHER), self.DENY + "homepass-1\n", allow=(HOME, "homepass-1"))
        self.assertEqual(code, 1, text)
        self.assertIn("line 2", text)

    def test_the_image_is_read_as_bytes_so_non_utf8_filler_is_fine(self):
        code, text = self.run_audit(bytes(range(256)) * 4 + HOME.encode(), self.DENY)
        self.assertEqual(code, 0, text)


    # ---- round 2 (review of #149): span rule, no echo of arguments, deny-file format, allowed minimum ----

    def raw(self, argv):
        """main() with its own output and anything it writes to stdout/stderr captured separately."""
        lines = []
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf), contextlib.redirect_stderr(buf):
            code = ica.main(argv, out=lines.append)
        return code, "\n".join(lines), buf.getvalue()

    def files(self, image, deny):
        ip = os.path.join(self.d.name, "image.bin")
        dp = os.path.join(self.d.name, "deny.txt")
        open(ip, "wb").write(image)
        open(dp, "wb").write(deny if isinstance(deny, bytes) else deny.encode())
        return ip, dp

    # F1: only an occurrence wholly inside an allowed occurrence is not another network
    def test_a_deny_value_that_contains_the_allowed_one_is_a_leak(self):
        # the joined name is a prefix of another network's name (a 2.4 and a 5 GHz pair)
        code, text = self.run_audit(self.img(HOME, HOME + "-5g"), HOME + "-5g\n")
        self.assertEqual(code, 1, text)
        self.assertIn("line 1", text)

    def test_a_deny_password_that_contains_the_allowed_password_is_a_leak(self):
        code, text = self.run_audit(self.img(HOME, "pw-main", "pw-main-other-net"), "pw-main-other-net\n", allow=(HOME, "pw-main"))
        self.assertEqual(code, 1, text)

    def test_a_deny_value_straddling_the_edge_of_an_allowed_one_is_a_leak(self):
        code, text = self.run_audit(self.img("abcdwxyz-other"), "wxyz-other\n", allow=("abcdwxyz",))
        self.assertEqual(code, 1, text)

    def test_a_deny_value_that_starts_before_an_allowed_one_is_a_leak(self):
        code, text = self.run_audit(self.img("other-abcdwxyz"), "other-abcd\n", allow=("abcdwxyz",))
        self.assertEqual(code, 1, text)

    def test_the_same_deny_value_inside_the_allowed_one_and_standing_alone_is_one_leak(self):
        code, text = self.run_audit(self.img("netpass-12345", "12345-x"), "12345\n", allow=("netpass-12345",))
        self.assertEqual(code, 1, text)
        self.assertIn("1 occurrence", text)

    def test_every_occurrence_of_the_allowed_value_is_a_span(self):
        # the deny entry sits inside the joined value, and the joined value is in the image twice
        code, text = self.run_audit(self.img("netpass-12345", "netpass-12345"), "2345\n", allow=("netpass-12345",))
        self.assertEqual(code, 0, text)

    def test_overlapping_occurrences_are_each_counted(self):
        code, text = self.run_audit(self.img(HOME, "aaaaa-xx"), "aaaa\n")
        self.assertEqual(code, 1, text)
        self.assertIn("2 occurrences", text)

    # F2: a mistake in the arguments never prints an argument
    def test_a_stray_bare_argument_is_not_echoed(self):
        ip, dp = self.files(self.img(HOME), self.DENY)
        code, text, other = self.raw([ip, "--deny-file", dp, "--allow", HOME, "straypass-9999"])
        self.assertEqual(code, 2, text)
        self.assertNotIn("straypass-9999", text + other)

    def test_the_equals_form_is_refused_without_echoing_the_value(self):
        ip, dp = self.files(self.img(HOME), self.DENY)
        code, text, other = self.raw([ip, "--deny-file", dp, "--allow=straypass-9999"])
        self.assertEqual(code, 2, text)
        self.assertNotIn("straypass-9999", text + other)

    def test_an_unknown_option_name_is_not_echoed(self):
        ip, dp = self.files(self.img(HOME), self.DENY)
        code, text, other = self.raw([ip, "--deny-file", dp, "--allow", HOME, "--secretflag-abc"])
        self.assertEqual(code, 2, text)
        self.assertNotIn("secretflag-abc", text + other)
        self.assertIn("position", text)

    # F3: a deny file is read exactly, so a blank that would make an entry never match is refused
    def test_an_entry_with_a_trailing_blank_is_refused_not_silently_dead(self):
        for body in (OTHER + " \n", OTHER + "\t\n", " " + OTHER + "\n"):
            code, text = self.run_audit(self.img(HOME, OTHER), body)
            self.assertEqual(code, 2, repr(body))
            self.assertIn("line 1", text)
            self.assertNotIn(OTHER, text)

    def test_a_quoted_entry_keeps_its_blanks(self):
        code, text = self.run_audit(self.img(HOME, "other pass "), '"other pass "\n')
        self.assertEqual(code, 1, text)
        self.assertIn("line 1", text)

    def test_a_quoted_entry_that_itself_starts_and_ends_with_a_quote(self):
        code, text = self.run_audit(self.img(HOME, '"quoted-pw"'), '""quoted-pw""\n')
        self.assertEqual(code, 1, text)

    def test_an_entry_starting_with_a_hash_is_a_value_not_a_comment(self):
        code, text = self.run_audit(self.img(HOME, "#hashpass-1"), "#hashpass-1\n")
        self.assertEqual(code, 1, text)
        code, text = self.run_audit(self.img(HOME), "#hashpass-1\n")
        self.assertEqual(code, 0, text)

    def test_a_hash_and_space_or_a_lone_hash_is_a_comment(self):
        code, text = self.run_audit(self.img(HOME, OTHER), "# a note\n#\n" + OTHER + "\n")
        self.assertEqual(code, 1, text)
        self.assertIn("line 3", text)

    def test_a_lone_cr_is_a_line_ending(self):
        code, text = self.run_audit(self.img(HOME, OTHER), b"first-entry-x\r" + OTHER.encode() + b"\r")
        self.assertEqual(code, 1, text)
        self.assertIn("line 2", text)

    def test_the_minimum_applies_to_the_value_inside_the_quotes(self):
        code, text = self.run_audit(self.img(HOME), '"abc"\n' + OTHER + "\n")
        self.assertEqual(code, 2, text)
        self.assertIn("line 1", text)

    def test_an_empty_quoted_entry_is_too_short(self):
        code, text = self.run_audit(self.img(HOME), '""\n' + OTHER + "\n")
        self.assertEqual(code, 2, text)
        self.assertIn("line 1", text)

    # F4: an allowed value is held to the same minimum, or it makes the positive control vacuous
    def test_an_empty_or_short_allowed_value_is_refused(self):
        for bad in ("", "abc"):
            code, text = self.run_audit(self.img(HOME), self.DENY, allow=(HOME, bad))
            self.assertEqual(code, 2, repr(bad))
            self.assertIn("--allow value 2", text)
            self.assertNotIn("abc", text)

    # low: bad bytes and exception text
    def test_a_non_utf8_allowed_argument_is_exit_2_with_no_traceback(self):
        ip, dp = self.files(self.img(HOME), self.DENY)
        code, text, other = self.raw([ip, "--deny-file", dp, "--allow", HOME, "--allow", "abc" + chr(0xDCFF) + "def"])
        self.assertEqual(code, 2, text)
        self.assertIn("--allow value 2", text)
        self.assertEqual(other, "")

    def test_an_exception_prints_its_class_name_only(self):
        ip, _ = self.files(self.img(HOME), self.DENY)
        code, text = self.run_audit(self.img(HOME), self.DENY)  # warm the temp dir
        missing = os.path.join(self.d.name, "SECRETNAME-deny.txt")
        code, text, other = self.raw([ip, "--deny-file", missing, "--allow", HOME])
        self.assertEqual(code, 2, text)
        self.assertIn("FileNotFoundError", text)
        self.assertNotIn("SECRETNAME", text + other)

    def test_a_directory_as_the_deny_file_is_exit_2_by_class_name(self):
        ip, _ = self.files(self.img(HOME), self.DENY)
        code, text, other = self.raw([ip, "--deny-file", self.d.name, "--allow", HOME])
        self.assertEqual(code, 2, text)
        self.assertIn("IsADirectoryError", text)


    # ---- round 3 (review): fail-open typos ----

    def test_an_unterminated_opening_quote_is_refused_by_line_number(self):
        for body in ('"' + OTHER + "\n", OTHER + '"\n', '"\n'):
            code, text, other = self.raw(self.argv_for(self.img(HOME, OTHER), body))
            self.assertEqual(code, 2, repr(body))
            self.assertIn("line 1", text)
            self.assertNotIn(OTHER, text + other)

    def test_a_value_that_ends_in_a_quote_is_written_wrapped(self):
        # `a"bc"` is half-quoted; `"a"bc""` is the same value, wrapped
        code, text = self.run_audit(self.img(HOME, 'pw"bc"d'), '"pw"bc"d"\n')
        self.assertEqual(code, 1, text)

    def test_a_well_wrapped_entry_after_a_bad_one_names_the_bad_line(self):
        code, text = self.run_audit(self.img(HOME), OTHER + "\n" + '"' + OTHER_PW + "\n")
        self.assertEqual(code, 2, text)
        self.assertIn("line 2", text)

    def argv_for(self, image, deny):
        ip, dp = self.files(image, deny)
        return [ip, "--deny-file", dp, "--allow", HOME]

    def test_a_utf16_deny_file_with_one_entry_and_no_line_break_is_refused(self):
        for enc in ("utf-16", "utf-16-le", "utf-16-be", "utf-32"):
            code, text, other = self.raw(self.argv_for(self.img(HOME, OTHER), OTHER.encode(enc)))
            self.assertEqual(code, 2, enc)
            self.assertIn("encoding", text, enc)
            self.assertNotIn(OTHER, text + other)

    def test_a_utf16_deny_file_with_line_breaks_is_refused(self):
        body = (OTHER + "\r\n" + OTHER_PW + "\r\n").encode("utf-16")
        code, text, other = self.raw(self.argv_for(self.img(HOME, OTHER), body))
        self.assertEqual(code, 2, text)
        self.assertIn("encoding", text)

    def test_a_nul_byte_anywhere_in_the_deny_file_is_refused(self):
        code, text, other = self.raw(self.argv_for(self.img(HOME, OTHER), OTHER.encode() + b"\n" + b"abc\x00defgh\n"))
        self.assertEqual(code, 2, text)
        self.assertIn("encoding", text)

    def test_a_utf16_byte_order_mark_alone_is_refused(self):
        code, text, other = self.raw(self.argv_for(self.img(HOME, OTHER), b"\xff\xfe" + OTHER.encode()))
        self.assertEqual(code, 2, text)
        self.assertIn("encoding", text)

    def test_a_big_endian_byte_order_mark_alone_is_refused(self):
        code, text, other = self.raw(self.argv_for(self.img(HOME, OTHER), b"\xfe\xff" + OTHER.encode()))
        self.assertEqual(code, 2, text)
        self.assertIn("encoding", text)

    def test_a_utf8_deny_file_with_non_ascii_text_is_still_read(self):
        code, text = self.run_audit(self.img(HOME, "caf\u00e9-net"), "caf\u00e9-net\n")
        self.assertEqual(code, 1, text)

    def test_the_summary_counts_the_comment_lines_it_skipped(self):
        code, text = self.run_audit(self.img(HOME), "# password-typo\n# another\n" + OTHER + "\n")
        self.assertEqual(code, 0, text)
        self.assertIn("2 comment lines skipped", text)
        code, text = self.run_audit(self.img(HOME, OTHER), "# one\n" + OTHER + "\n")
        self.assertEqual(code, 1, text)
        self.assertIn("1 comment line skipped", text)
        code, text = self.run_audit(self.img(HOME), OTHER + "\n")
        self.assertIn("0 comment lines skipped", text)


if __name__ == "__main__":
    unittest.main()
