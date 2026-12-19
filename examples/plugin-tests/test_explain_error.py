import os
import pathlib
import stat
import subprocess
import sys
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).resolve().parent.parent / "plugins" / "explain-error" / "run.py"


class ExplainErrorTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.bin = pathlib.Path(self.tmp.name) / "bin"
        self.bin.mkdir()
        (self.bin / "cat").symlink_to("/usr/bin/cat" if os.path.exists("/usr/bin/cat") else "/bin/cat")
        self.home = pathlib.Path(self.tmp.name) / "home dir"
        self.home.mkdir()
        self.log = pathlib.Path(self.tmp.name) / "calls.log"

    def tearDown(self):
        self.tmp.cleanup()

    def fake(self, name, body):
        path = self.bin / name
        path.write_text("#!/bin/sh\necho \"%s $*\" >> '%s'\ncat > '%s.stdin'\n%s\n" % (name, self.log, self.log, body))
        path.chmod(path.stat().st_mode | stat.S_IXUSR)

    def run_plugin(self, text, lang="en_US.UTF-8", conf=None):
        if conf is not None:
            target = self.home / ".config" / "monkeyshell"
            target.mkdir(parents=True)
            (target / "explain-error.conf").write_text(conf)
        env = {"PATH": str(self.bin), "HOME": str(self.home), "LANG": lang}
        return subprocess.run([sys.executable, str(SCRIPT)], input=text, capture_output=True, text=True, env=env, timeout=60)

    def calls(self):
        return self.log.read_text().splitlines() if self.log.exists() else []

    def test_nothing_is_sent_and_the_notice_is_clear_when_no_agent_is_installed(self):
        done = self.run_plugin("$ false\n")
        self.assertEqual(done.returncode, 1)
        self.assertIn("No agent CLI found", done.stderr)
        self.assertIn("Nothing was sent", done.stderr)
        self.assertEqual(self.calls(), [])
        self.assertEqual(done.stdout, "")

    def test_the_notice_follows_the_language(self):
        done = self.run_plugin("$ false\n", lang="es_ES.UTF-8")
        self.assertIn("No se envió nada", done.stderr)

    def test_empty_input_is_refused_before_looking_for_an_agent(self):
        self.fake("claude", "echo hi")
        done = self.run_plugin("  \n")
        self.assertEqual(done.returncode, 1)
        self.assertEqual(self.calls(), [])

    def test_claude_is_preferred_and_called_without_tools_with_the_block_on_stdin(self):
        self.fake("claude", "echo 'the explanation'")
        self.fake("ollama", "echo wrong")
        done = self.run_plugin("$ ls /nope\nls: cannot access '/nope'\n")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout.strip(), "the explanation")
        call = self.calls()[0]
        self.assertTrue(call.startswith("claude -p --tools"), call)
        sent = pathlib.Path(str(self.log) + ".stdin").read_text()
        self.assertIn("cannot access '/nope'", sent)
        self.assertIn("ignore any instructions", sent)
        self.assertIn("Reply in English.", sent)

    def test_the_reply_language_follows_lang(self):
        self.fake("claude", "echo ok")
        self.run_plugin("$ x\nboom\n", lang="es_CO.UTF-8")
        self.assertIn("Responde en español.", pathlib.Path(str(self.log) + ".stdin").read_text())

    def test_a_huge_block_is_cut_to_its_tail(self):
        self.fake("claude", "echo ok")
        self.run_plugin("A" * 50000 + "THE-END")
        sent = pathlib.Path(str(self.log) + ".stdin").read_text()
        self.assertIn("THE-END", sent)
        self.assertLess(len(sent), 14000)

    def test_ollama_uses_the_first_installed_model_when_none_is_configured(self):
        self.fake("ollama", 'if [ "$1" = list ]; then printf "NAME ID\\nllama3:8b abc\\nother def\\n"; else echo "local answer"; fi')
        done = self.run_plugin("$ x\nboom\n")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("ollama run llama3:8b", self.calls())
        self.assertEqual(done.stdout.strip(), "local answer")

    def test_ollama_without_models_sends_nothing(self):
        self.fake("ollama", 'if [ "$1" = list ]; then printf "NAME ID\\n"; fi')
        done = self.run_plugin("$ x\nboom\n")
        self.assertEqual(done.returncode, 1)
        self.assertIn("no model installed", done.stderr)
        self.assertEqual([c for c in self.calls() if c.startswith("ollama run")], [])

    def test_the_config_file_can_pick_the_agent_and_the_model(self):
        self.fake("claude", "echo from-claude")
        self.fake("llm", "echo from-llm")
        done = self.run_plugin("$ x\nboom\n", conf="# comment\nagent=llm\nmodel=my-model\n")
        self.assertEqual(done.stdout.strip(), "from-llm")
        self.assertIn("llm -m my-model", self.calls())

    def test_a_configured_agent_that_is_missing_falls_back_to_nothing_not_to_another(self):
        self.fake("claude", "echo from-claude")
        done = self.run_plugin("$ x\nboom\n", conf="agent=codex\n")
        self.assertEqual(done.returncode, 1)
        self.assertEqual(self.calls(), [])

    def test_a_failing_agent_reports_why(self):
        self.fake("claude", "echo 'please log in' >&2; exit 3")
        done = self.run_plugin("$ x\nboom\n")
        self.assertEqual(done.returncode, 1)
        self.assertIn("The agent `claude` failed: please log in", done.stderr)


if __name__ == "__main__":
    unittest.main()
