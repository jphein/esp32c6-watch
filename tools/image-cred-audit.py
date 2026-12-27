#!/usr/bin/env python3
"""image-cred-audit: a firmware image holds the credentials of ONE network, not every network the fleet knows (#114).

The shipped image (`watch.bin`) is a credential-bearing artifact: anyone who gets a copy, from an OTA server left
running or a laptop, reads every string in it. The build takes one SSID and password from the environment
(`WIFI_SSID`, `WIFI_PASS`, gitignored `.cargo/config.toml`); this check proves nothing ELSE a person has listed ended
up in the image.

    tools/image-cred-audit.py IMAGE --allow <joined ssid> --allow <joined password> --deny-file <private list>

The deny file is a private list, one value per line (SSIDs and passwords of every other network), kept OUTSIDE the
repo: blank lines and `#` lines are skipped, CRLF and a BOM are tolerated, and an entry shorter than 4 bytes is
refused (it would match anything). The image is read as bytes and searched for each entry as UTF-8.

What makes the answer trustworthy:
- Positive control: every `--allow` value must be found in the image, or the search is not looking at the
  right bytes (exit 2). A clean result from an instrument that cannot see the joined network proves nothing.
- A deny entry that is itself an allowed value, or sits inside one (`home` in `home-5g`), is not another
  network: allowed occurrences are masked before the search.
- An empty deny list, a missing file or a missing `--allow` is exit 2, never 0.
- Output names the deny file's LINE NUMBER and a count, never a value: the log must not become a copy of the secrets.

Named limit: UTF-8 bytes only. A value stored split, encoded or compressed is not found; the image holds these
as plain `&'static str` data.

Exit 0 clean, 1 a leak, 2 the check could not do its job.
"""
import sys

MIN_LEN = 4


def read_deny(path):
    """[(line number, bytes)] from the deny file; ValueError('line N') for an entry that is too short."""
    raw = open(path, "rb").read()
    if raw.startswith(b"\xef\xbb\xbf"):
        raw = raw[3:]
    entries = []
    for no, line in enumerate(raw.split(b"\n"), 1):
        line = line.rstrip(b"\r")
        if not line.strip() or line.lstrip().startswith(b"#"):
            continue
        if len(line) < MIN_LEN:
            raise ValueError(f"deny file line {no} is shorter than {MIN_LEN} bytes")
        entries.append((no, line))
    return entries


def main(argv, out=print):
    image = deny_file = None
    allow = []
    it = iter(argv)
    for a in it:
        if a == "--allow":
            allow.append(next(it, None))
        elif a == "--deny-file":
            deny_file = next(it, None)
        elif image is None and not a.startswith("--"):
            image = a
        else:
            out(f"image-cred-audit: unknown argument {a!r}")
            return 2
    if image is None or deny_file is None or not allow or None in allow:
        out("usage: image-cred-audit.py IMAGE --allow VALUE [--allow VALUE ...] --deny-file FILE")
        return 2
    try:
        data = open(image, "rb").read()
        entries = read_deny(deny_file)
    except (OSError, ValueError) as e:
        out(f"image-cred-audit: cannot read its inputs ({e if isinstance(e, ValueError) else type(e).__name__})")
        return 2
    if not entries:
        out("image-cred-audit: the deny file lists nothing; a clean result from an empty list proves nothing")
        return 2
    allowed = [a.encode() for a in allow]
    for i, a in enumerate(allowed, 1):
        if a not in data:
            out(f"image-cred-audit: positive control failed: allowed value {i} is not in the image, so this search is not looking at the joined network")
            return 2
    masked = data
    for a in sorted(allowed, key=len, reverse=True):
        masked = masked.replace(a, b"\0" * len(a))
    leaks = 0
    for no, value in entries:
        n = masked.count(value)
        if n:
            leaks += 1
            out(f"LEAK: deny file line {no} found in the image ({n} occurrence{'s' if n != 1 else ''})")
    if leaks:
        out(f"image-cred-audit: {leaks} listed value(s) outside the joined network are in the image")
        return 1
    out(f"image-cred-audit: clean ({len(entries)} deny entries checked, positive control ok)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
