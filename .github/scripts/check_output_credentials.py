#!/usr/bin/env python3
"""Fail when test output contains the Studio password or a session token.

Usage: check_output_credentials.py PATH [PATH ...]

Scans every file under the given paths for the value of STUDIO_PASSWORD, raw
or as escaped by XML, JSON or Rust debug output, and for anything shaped like a
signed JWT. Findings are reported by file and line, never by value. Paths that
do not exist are skipped.

Exit status: 0 when nothing is found, 1 when a credential is found.
"""

import json
import os
import re
import sys
from html import escape
from pathlib import Path

JWT = re.compile(rb"eyJ[\w-]{10,}\.eyJ[\w-]{10,}\.[\w-]{20,}")


def password_forms(password):
    """Return the encodings of the password that test output can contain."""
    if not password:
        return set()
    quoted = {password, json.dumps(password, ensure_ascii=False)[1:-1]}
    forms = set(quoted)
    for text in quoted:
        forms.add(escape(text, quote=False))
        forms.add(escape(text, quote=True))
        forms.add(escape(text, quote=False).replace('"', "&quot;"))
    return {form.encode() for form in forms}


def scan_file(path, forms):
    """Yield (line number, kind) for each line holding a credential."""
    with path.open("rb") as stream:
        for number, line in enumerate(stream, 1):
            if any(form in line for form in forms):
                yield number, "Studio password"
            if JWT.search(line):
                yield number, "session token"


def find_files(paths):
    """Yield every regular file at or under the given paths."""
    for path in map(Path, paths):
        if path.is_file():
            yield path
        elif path.is_dir():
            yield from (p for p in sorted(path.rglob("*")) if p.is_file())


def main(paths):
    """Scan the paths, print findings and return the exit status."""
    if not paths:
        raise SystemExit("usage: check_output_credentials.py PATH [PATH ...]")
    forms = password_forms(os.environ.get("STUDIO_PASSWORD", ""))
    files = found = 0
    for path in find_files(paths):
        files += 1
        for number, kind in scan_file(path, forms):
            found += 1
            print(f"::error::{path.as_posix()}:{number} contains a {kind}")
    if found:
        print("Credentials found; the test output must not be uploaded.")
        return 1
    print(f"No credentials found in {files} file(s).")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
