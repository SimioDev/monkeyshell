import os
import pathlib
import subprocess
import tomllib
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent / "plugins" / "prompt-pack"


def run(prompt, **env):
    full = {"PATH": os.environ.get("PATH", ""), **env}
    return subprocess.run([str(ROOT / "run.sh"), prompt], capture_output=True, text=True, env=full)


class PromptPackTests(unittest.TestCase):
    def manifest(self):
        return tomllib.loads((ROOT / "plugin.toml").read_text())

    def test_every_action_has_a_prompt_in_both_languages(self):
        actions = self.manifest()["actions"]
        self.assertGreaterEqual(len(actions), 8)
        self.assertLessEqual(len(actions), 20)
        for action in actions:
            self.assertEqual(action["command"][0], "./run.sh")
            for lang in ("en", "es"):
                text = (ROOT / "prompts" / lang / (action["id"] + ".txt")).read_text()
                self.assertGreater(len(text), 40)
                self.assertFalse(text.endswith("\n"), "a trailing newline would press Enter")

    def test_the_language_follows_the_environment(self):
        self.assertTrue(run("write-tests", LANG="en_US.UTF-8").stdout.startswith("Write tests"))
        self.assertTrue(run("write-tests", LANG="es_ES.UTF-8").stdout.startswith("Escribe pruebas"))
        self.assertTrue(run("write-tests").stdout.startswith("Write tests"))
        self.assertTrue(run("write-tests", LC_ALL="es_CO.UTF-8", LANG="en_US.UTF-8").stdout.startswith("Escribe"))

    def test_unknown_or_malicious_ids_are_refused(self):
        for bad in ("nope", "../../etc/passwd", "a b", "", "x;y"):
            done = run(bad)
            self.assertEqual(done.returncode, 2, bad)
            self.assertEqual(done.stdout, "")

    def test_no_secrets_or_network_in_the_prompts(self):
        for path in (ROOT / "prompts").rglob("*.txt"):
            self.assertNotIn("http", path.read_text())

    def test_permissions_are_minimal(self):
        self.assertEqual(self.manifest()["permissions"], ["paste_to_pane"])


if __name__ == "__main__":
    unittest.main()
