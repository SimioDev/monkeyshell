import datetime
import importlib.util
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent / "plugins" / "agent-cost"
spec = importlib.util.spec_from_file_location("agent_cost", ROOT / "run.py")
cost = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cost)


def stamp(days_ago):
    moment = datetime.datetime.now(datetime.timezone.utc)
    if days_ago:
        moment -= datetime.timedelta(days=days_ago, minutes=1)
    return moment.strftime("%Y-%m-%dT%H:%M:%S.000Z")


def entry(message_id, model, output, days_ago=0, cwd="/work/my app", inp=2, write=100, read=1000, kind="assistant"):
    return json.dumps(
        {
            "type": kind,
            "timestamp": stamp(days_ago),
            "cwd": cwd,
            "message": {
                "id": message_id,
                "model": model,
                "usage": {"input_tokens": inp, "cache_creation_input_tokens": write, "cache_read_input_tokens": read, "output_tokens": output},
            },
        }
    )


class AgentCostTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.home = pathlib.Path(self.tmp.name)
        self.logs = self.home / ".claude" / "projects" / "-work-my-app"
        self.logs.mkdir(parents=True)

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, name, lines):
        (self.logs / name).write_text("\n".join(lines) + "\n")

    def run_script(self, period, lang="en_US.UTF-8", prices=None):
        if prices is not None:
            target = self.home / ".config" / "monkeyshell"
            target.mkdir(parents=True)
            (target / "agent-cost-prices.json").write_text(json.dumps(prices))
        env = {"HOME": str(self.home), "LANG": lang, "PATH": os.environ.get("PATH", "")}
        return subprocess.run([sys.executable, "-I", str(ROOT / "run.py"), period], capture_output=True, text=True, env=env, timeout=60)

    def test_streamed_duplicates_count_once_and_the_final_output_wins(self):
        self.write("a.jsonl", [entry("m1", "claude-sonnet-5", 10), entry("m1", "claude-sonnet-5", 250), entry("m1", "claude-sonnet-5", 250)])
        done = self.run_script("today")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("Requests: 1", done.stdout)
        self.assertIn("output 250", done.stdout)
        self.assertIn("cache read 1,000", done.stdout)

    def test_the_period_window_excludes_older_requests(self):
        self.write("a.jsonl", [entry("new", "claude-sonnet-5", 5, 0), entry("old", "claude-sonnet-5", 7, 3), entry("older", "claude-sonnet-5", 9, 40)])
        self.assertIn("Requests: 1", self.run_script("today").stdout)
        self.assertIn("Requests: 2", self.run_script("week").stdout)
        self.assertIn("Requests: 2", self.run_script("month").stdout)

    def test_models_and_projects_are_grouped_and_malformed_lines_are_ignored(self):
        self.write(
            "a.jsonl",
            [
                entry("a", "claude-opus-5-5", 10, cwd="/w/alpha"),
                entry("b", "claude-sonnet-5-5", 20, cwd="/w/beta"),
                entry("c", "<synthetic>", 5),
                "not json {{{ \"usage\"",
                json.dumps({"type": "user", "message": {"usage": {"input_tokens": 1}}}),
                json.dumps({"type": "assistant", "timestamp": "garbage", "message": {"model": "x", "usage": {}}}),
                entry("d", "claude-sonnet-5-5", 30, cwd="/w/beta"),
            ],
        )
        out = self.run_script("today").stdout
        self.assertIn("claude-opus-5-5: 1 requests", out)
        self.assertIn("claude-sonnet-5-5: 2 requests", out)
        self.assertNotIn("synthetic", out)
        self.assertIn("beta: 2 requests", out)
        self.assertIn("alpha: 1 requests", out)

    def test_cost_needs_the_users_prices_and_is_otherwise_not_invented(self):
        self.write("a.jsonl", [entry("a", "claude-sonnet-5-5", 1_000_000, inp=1_000_000, write=0, read=0)])
        without = self.run_script("today").stdout
        self.assertIn("Cost: not shown", without)
        self.assertNotIn("$", without)

    def test_cost_with_prices_and_a_model_without_prices(self):
        self.write(
            "a.jsonl",
            [entry("a", "claude-sonnet-5-5", 1_000_000, inp=1_000_000, write=0, read=0), entry("b", "mystery", 5)],
        )
        out = self.run_script("today", prices={"claude-sonnet-5-5": {"input": 3, "output": 15}}).stdout
        self.assertIn("Estimated cost with your prices: $18.00", out)
        self.assertIn("Cost not shown for: mystery", out)

    def test_broken_prices_file_is_ignored(self):
        self.write("a.jsonl", [entry("a", "claude-sonnet-5-5", 5)])
        target = self.home / ".config" / "monkeyshell"
        target.mkdir(parents=True)
        (target / "agent-cost-prices.json").write_text("{nope")
        out = self.run_script("today").stdout
        self.assertIn("Cost: not shown", out)

    def test_spanish_report_and_the_unverified_notice(self):
        self.write("a.jsonl", [entry("a", "claude-sonnet-5-5", 5)])
        out = self.run_script("week", lang="es_ES.UTF-8").stdout
        self.assertIn("últimos 7 días", out)
        self.assertIn("No verificado y no leído", out)
        self.assertIn("Codex", out)

    def test_no_logs_directory_is_a_clear_error(self):
        empty = pathlib.Path(self.tmp.name) / "other"
        empty.mkdir()
        env = {"HOME": str(empty), "LANG": "en_US.UTF-8", "PATH": os.environ.get("PATH", "")}
        done = subprocess.run([sys.executable, "-I", str(ROOT / "run.py"), "today"], capture_output=True, text=True, env=env)
        self.assertEqual(done.returncode, 1)
        self.assertIn("No Claude Code logs found", done.stderr)

    def test_a_period_with_no_requests_says_so(self):
        self.write("a.jsonl", [entry("old", "claude-sonnet-5", 7, 40)])
        self.assertIn("No requests in that period.", self.run_script("today").stdout)


if __name__ == "__main__":
    unittest.main()
