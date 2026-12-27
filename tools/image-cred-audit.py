#!/usr/bin/env python3
"""image-cred-audit: a firmware image holds the credentials of ONE network, not every network the fleet knows (#114).

The shipped image (`watch.bin`) is a credential-bearing artifact: anyone who gets a copy, from an OTA server left
running or a laptop, reads every string in it. The build takes one SSID and password from the environment
(`WIFI_SSID`, `WIFI_PASS`, gitignored `.cargo/config.toml`); this check proves nothing ELSE a person has listed ended
up in the image.

    tools/image-cred-audit.py IMAGE --allow <joined ssid> --allow <joined password> --deny-file <private list>

The deny file is a private list, one value per line (SSIDs and passwords of every other network), kept OUTSIDE the
repo. It is read exactly, so a blank that would make an entry never match is refused rather than ignored:
- A line is a comment only if it is `#` alone or starts with `# ` (hash, space). `#hunter2x` is a VALUE.
- Blank lines are skipped. CR, LF and CRLF end a line; a BOM is tolerated.
- An entry with a leading or trailing blank is refused (exit 2, by line number). To list a value that has one, or
  that starts with `# `, put it in double quotes: `"my pass "` is `my pass `. Quotes are only the wrapper, and a
  value that itself starts and ends with a quote is written `""like this""`.
- An entry with a quote at one end only is refused (a typo would never match); the wrapped form handles every value.
- An entry (or an `--allow` value) shorter than 4 bytes is refused: it would match anything, or nothing.
- A file with a NUL byte or a UTF-16/UTF-32 byte-order mark is refused (exit 2, "encoding"): save it as UTF-8.
- The summary says how many comment lines were skipped, so an unquoted `# password` that became a comment shows.
The image is read as bytes and searched for each entry as UTF-8.

What makes the answer trustworthy:
- Positive control: every `--allow` value must be found in the image, or the search is not looking at the
  right bytes (exit 2). A clean result from an instrument that cannot see the joined network proves nothing.
- What counts as another network: an occurrence of a deny entry that does NOT lie wholly inside an occurrence of an
  allowed value. So `home` inside `home-main` is not another network, but `home-main-5g` (which CONTAINS the joined
  name) is, and so is an entry that only overlaps the edge of an allowed value.
- An empty deny list, a missing file, a missing `--allow` or a bad argument is exit 2, never 0.
- Output names the deny file's LINE NUMBER, an argument's POSITION and a count, never a value; an unexpected error
  prints only its class name. The log must not become a copy of the secrets.

Known limits: the "wholly inside an allowed occurrence" test is quadratic in the worst case (very many occurrences of a
very short entry against many allowed occurrences); a real image is nowhere near that.
Named limits: UTF-8 bytes only (UTF-16, a value with bytes between its characters, a different case, a compressed or
flash-encrypted image are not found; the positive control catches the last two, since the joined values would not be
found either). The allowed values are on the command line, so another user of a shared host can read them in the
process list: they are the joined network's own values, already in the image. The deny file is read from the path
given, with no permission check: keep it outside the repo, mode 0600.

Exit 0 clean, 1 a leak, 2 the check could not do its job.
"""
import re
import sys

MIN_LEN = 4


class InputError(Exception):
    """A problem with the inputs whose text is safe to print (line numbers and positions only)."""


COMMENT = object()


def parse_entry(line, no):
    """The value on one deny-file line; None for a blank line, COMMENT for a comment line."""
    if not line.strip():
        return None
    if line == b"#" or line.startswith(b"# "):
        return COMMENT
    if len(line) >= 2 and line.startswith(b'"') and line.endswith(b'"'):
        value = line[1:-1]
    else:
        if line.startswith(b'"') or line.endswith(b'"'):
            raise InputError(f"deny file line {no} has a quote at one end only; wrap the whole value in quotes (a value that starts or ends with a quote is written \"\"like this\"\")")
        if line != line.strip():
            raise InputError(f"deny file line {no} has a leading or trailing blank; quote it (\"...\") if it belongs to the value")
        value = line
    if len(value) < MIN_LEN:
        raise InputError(f"deny file line {no} is shorter than {MIN_LEN} bytes")
    return value


def read_deny(path):
    """([(line number, bytes)], number of comment lines skipped) from the deny file."""
    with open(path, "rb") as fh:
        raw = fh.read()
    if raw.startswith(b"\xef\xbb\xbf"):
        raw = raw[3:]
    # UTF-16 and UTF-32 text is full of NUL bytes (or opens with their byte-order mark): read as UTF-8 it would be
    # a value that never matches, and the check would say clean. Refuse it.
    if b"\x00" in raw or raw.startswith((b"\xff\xfe", b"\xfe\xff")):
        raise InputError("deny file is not plain UTF-8 text (a NUL byte or a UTF-16/UTF-32 mark: encoding); save it as UTF-8")
    entries = []
    comments = 0
    for no, line in enumerate(re.split(rb"\r\n|\n|\r", raw), 1):
        value = parse_entry(line, no)
        if value is COMMENT:
            comments += 1
        elif value is not None:
            entries.append((no, value))
    return entries, comments


def occurrences(data, value):
    """Start offsets of every occurrence of value in data, overlapping ones included."""
    out = []
    at = data.find(value)
    while at != -1:
        out.append(at)
        at = data.find(value, at + 1)
    return out


def main(argv, out=print):
    image = deny_file = None
    allow = []
    it = iter(argv)
    for pos, a in enumerate(it, 1):
        if a == "--allow":
            allow.append(next(it, None))
        elif a == "--deny-file":
            deny_file = next(it, None)
        elif image is None and not a.startswith("--"):
            image = a
        else:
            out(f"image-cred-audit: unrecognised argument at position {pos}")
            return 2
    if image is None or deny_file is None or not allow or None in allow:
        out("usage: image-cred-audit.py IMAGE --allow VALUE [--allow VALUE ...] --deny-file FILE")
        return 2
    allowed = []
    for i, a in enumerate(allow, 1):
        try:
            b = a.encode("utf-8")
        except UnicodeEncodeError:
            out(f"image-cred-audit: --allow value {i} is not valid UTF-8")
            return 2
        if len(b) < MIN_LEN:
            out(f"image-cred-audit: --allow value {i} is shorter than {MIN_LEN} bytes")
            return 2
        allowed.append(b)
    try:
        with open(image, "rb") as fh:
            data = fh.read()
        entries, comments = read_deny(deny_file)
    except InputError as e:
        out(f"image-cred-audit: cannot read its inputs ({e})")
        return 2
    except Exception as e:  # the class name only: an exception's text can hold a path or a value
        out(f"image-cred-audit: cannot read its inputs ({type(e).__name__})")
        return 2
    if not entries:
        out("image-cred-audit: the deny file lists nothing; a clean result from an empty list proves nothing")
        return 2
    spans = []
    for i, a in enumerate(allowed, 1):
        at = occurrences(data, a)
        if not at:
            out(f"image-cred-audit: positive control failed: allowed value {i} is not in the image, so this search is not looking at the joined network")
            return 2
        spans += [(s, s + len(a)) for s in at]
    leaks = 0
    for no, value in entries:
        n = sum(
            1
            for s in occurrences(data, value)
            if not any(s0 <= s and s + len(value) <= e0 for s0, e0 in spans)
        )
        if n:
            leaks += 1
            out(f"LEAK: deny file line {no} found in the image ({n} occurrence{'s' if n != 1 else ''})")
    skipped = f"{comments} comment line{'s' if comments != 1 else ''} skipped"
    if leaks:
        out(f"image-cred-audit: {leaks} listed value(s) outside the joined network are in the image ({skipped})")
        return 1
    out(f"image-cred-audit: clean ({len(entries)} deny entries checked, {skipped}, positive control ok)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
