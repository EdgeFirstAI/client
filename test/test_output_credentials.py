# SPDX-License-Identifier: Apache-2.0
# Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

"""Tests for .github/scripts/check_output_credentials.py."""

import base64
import contextlib
import importlib.util
import io
import tempfile
from pathlib import Path
from unittest import TestCase, main, mock

SCRIPT = (
    Path(__file__).resolve().parents[1]
    / ".github"
    / "scripts"
    / "check_output_credentials.py"
)
SPEC = importlib.util.spec_from_file_location("check_output", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
check_output = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(check_output)

PASSWORD = 'p&ss<w0rd>"\\end'


def _b64(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


JWT = ".".join(
    (
        _b64(b'{"alg":"HS256","typ":"JWT"}'),
        _b64(b'{"username":"nobody","exp":2000000000}'),
        _b64(bytes(range(32))),
    )
)
UNSIGNED = ".".join(
    (_b64(b'{"alg":"none","typ":"JWT"}'), _b64(b'{"exp":2000000000}'), "c2ln")
)


class OutputCredentialsTest(TestCase):
    """Scan sample test output for a password and a session token."""

    def scan(self, text, password=PASSWORD):
        """Scan one file holding text; return the exit status and report."""
        report = io.StringIO()
        environ = mock.patch.dict("os.environ", {"STUDIO_PASSWORD": password})
        with tempfile.TemporaryDirectory() as folder, environ:
            nested = Path(folder, "nested")
            nested.mkdir()
            Path(nested, "junit.xml").write_text(text, encoding="utf-8")
            with contextlib.redirect_stdout(report):
                status = check_output.main([folder, f"{folder}/missing"])
        return status, report.getvalue()

    def test_clean_output_passes(self):
        """Ordinary output, redacted tokens and short stubs are accepted."""
        for text in (
            "PASS test_version\n",
            '{"token":"[REDACTED]"}\n',
            f"{UNSIGNED}\n",
        ):
            with self.subTest(text=text):
                self.assertEqual(self.scan(text)[0], 0)

    def test_password_is_found_in_every_encoding(self):
        """The password is found raw and escaped."""
        for form in (
            PASSWORD,
            'p&ss<w0rd>\\"\\\\end',
            'p&amp;ss&lt;w0rd&gt;"\\end',
            "p&amp;ss&lt;w0rd&gt;&quot;\\end",
            'p&amp;ss&lt;w0rd&gt;\\"\\\\end',
            "p&amp;ss&lt;w0rd&gt;\\&quot;\\\\end",
        ):
            with self.subTest(form=form):
                status, report = self.scan(f"ok\nOk({form})\n")
                self.assertEqual(status, 1)
                self.assertIn("junit.xml:2 contains a Studio password", report)
                self.assertNotIn(form, report)

    def test_session_token_is_found(self):
        """A signed JWT is found and not repeated in the report."""
        status, report = self.scan(f"Token: {JWT}\n")
        self.assertEqual(status, 1)
        self.assertIn("junit.xml:1 contains a session token", report)
        self.assertNotIn(JWT, report)

    def test_unset_password_still_finds_tokens(self):
        """An empty password matches nothing; tokens are still found."""
        self.assertEqual(self.scan("ok\n", password="")[0], 0)
        self.assertEqual(self.scan(JWT, password="")[0], 1)


if __name__ == "__main__":
    main()
