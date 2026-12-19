import importlib.util
import pathlib
import subprocess
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent / "plugins" / "redact-secrets"
spec = importlib.util.spec_from_file_location("redact", ROOT / "redact.py")
redact = importlib.util.module_from_spec(spec)
spec.loader.exec_module(redact)


class RedactTests(unittest.TestCase):
    def check(self, text, secret, kind):
        out, count = redact.redact(text)
        self.assertNotIn(secret, out, out)
        self.assertIn("[REDACTED:%s]" % kind, out)
        self.assertGreaterEqual(count, 1)

    def test_aws_access_key(self):
        self.check("key AKIAIOSFODNN7EXAMPLE here", "AKIAIOSFODNN7EXAMPLE", "aws-access-key")

    def test_aws_secret_assignment(self):
        secret = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"
        out, _ = redact.redact("aws_secret_access_key = " + secret)
        self.assertNotIn(secret, out)
        self.assertTrue(out.startswith("aws_secret_access_key = "))

    def test_github_tokens(self):
        token = "ghp_" + "a1B2c3D4e5" * 4
        self.check("export X=" + token, token, "github-token")
        pat = "github_pat_" + "A1b2C3d4E5f6G7h8I9j0K1" + "_" + "x" * 30
        self.check("remote https://x:" + pat, pat, "github-token")

    def test_jwt(self):
        jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dBjftJeZ4CVPmB92K27uhbUJU1p1r_wW1gFWFOEjXk"
        self.check("token is " + jwt, jwt, "jwt")

    def test_private_key_block(self):
        body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC\nabcdefghij"
        text = "before\n-----BEGIN PRIVATE KEY-----\n" + body + "\n-----END PRIVATE KEY-----\nafter"
        out, count = redact.redact(text)
        self.assertNotIn("MIIEvQ", out)
        self.assertEqual(out, "before\n[REDACTED:private-key]\nafter")
        self.assertEqual(count, 1)

    def test_rsa_and_openssh_blocks_and_unterminated_block(self):
        for label in ("RSA PRIVATE KEY", "OPENSSH PRIVATE KEY", "EC PRIVATE KEY"):
            text = "-----BEGIN %s-----\nSECRETDATA\n-----END %s-----" % (label, label)
            self.assertEqual(redact.redact(text)[0], "[REDACTED:private-key]")
        cut = "-----BEGIN PRIVATE KEY-----\nSECRETDATA but the selection stops"
        self.assertNotIn("SECRETDATA", redact.redact(cut)[0])

    def test_password_in_url_keeps_the_rest(self):
        out, _ = redact.redact("git clone https://alice:s3cr3tpass@example.com/repo.git")
        self.assertEqual(out, "git clone https://alice:[REDACTED:url-password]@example.com/repo.git")
        out, _ = redact.redact("postgres://user:pa%24%24@db:5432/app and mongodb+srv://u:p@h")
        self.assertNotIn("pa%24%24", out)
        self.assertIn("db:5432/app", out)

    def test_url_without_password_is_untouched(self):
        text = "see https://example.com:8080/path and ssh://git@github.com/x/y"
        self.assertEqual(redact.redact(text), (text, 0))

    def test_authorization_header(self):
        out, _ = redact.redact("Authorization: Bearer abcdef1234567890XYZ")
        self.assertEqual(out, "Authorization: Bearer [REDACTED:bearer]")

    def test_generic_assignment(self):
        out, _ = redact.redact("DB_PASSWORD=hunter2hunter2\nAPI_KEY: abcdef123456\nname=public")
        self.assertNotIn("hunter2", out)
        self.assertNotIn("abcdef123456", out)
        self.assertIn("name=public", out)

    def test_anthropic_and_slack(self):
        self.check("sk-ant-api03-" + "x" * 40, "x" * 40, "anthropic-key")
        self.check("xoxb-1234567890-abcdefghij", "abcdefghij", "slack-token")

    def test_plain_text_is_unchanged(self):
        text = "ls -la\ntotal 8\ndrwxr-xr-x 2 me me 4096 Dec 19 12:00 .\nerror: something failed at line 42\n"
        self.assertEqual(redact.redact(text), (text, 0))

    def test_script_reads_stdin_and_writes_stdout_with_invalid_utf8(self):
        data = b"password=hunter2hunter2 \xff\xfe ok"
        done = subprocess.run([sys.executable, str(ROOT / "redact.py")], input=data, capture_output=True)
        self.assertEqual(done.returncode, 0)
        out = done.stdout.decode("utf-8")
        self.assertNotIn("hunter2", out)
        self.assertIn("ok", out)


if __name__ == "__main__":
    unittest.main()
