#!/usr/bin/env python3
"""Host tests for tools/image-cred-audit.py (#114). The values below are made up."""
import importlib.util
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


if __name__ == "__main__":
    unittest.main()
