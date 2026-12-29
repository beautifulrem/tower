#!/usr/bin/env python3
"""Unit and RPC smoke tests for tools/demo-engine/demo_pi.py trigger matching."""
import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import demo_pi


def run_rpc_prompt(intent, lang="en"):
    """Launch demo_pi.py over stdio RPC, send one prompt, and collect events."""
    with tempfile.TemporaryDirectory() as tmp:
        env = os.environ.copy()
        env["PI_DEMO_DELAY"] = "0"
        env["TOWER_LANG"] = lang
        with subprocess.Popen(
            [sys.executable, os.path.join(HERE, "demo_pi.py"), "--session-dir", tmp],
            cwd=tmp,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=env,
        ) as proc:
            assert proc.stdin is not None and proc.stdout is not None
            message = f"## Intent\n{intent}\n\n- C1 Cart tests pass\n"
            proc.stdin.write(json.dumps({"id": "1", "type": "prompt", "message": message}) + "\n")
            proc.stdin.flush()

            events = []
            for line in proc.stdout:
                ev = json.loads(line)
                events.append(ev)
                if ev.get("type") == "extension_ui_request":
                    proc.stdin.write(
                        json.dumps({"type": "extension_ui_response", "id": ev["id"], "value": "Before"}) + "\n"
                    )
                    proc.stdin.flush()
                elif ev.get("type") == "agent_settled":
                    break

            proc.stdin.close()
            proc.wait(timeout=10)
            return events


class TriggerHelperTests(unittest.TestCase):
    def test_english_triggers_case_insensitive_on_word_boundaries(self):
        self.assertTrue(demo_pi.has_trigger("Please ask before fixing total()", ("询问",), ("ask",)))
        self.assertTrue(demo_pi.has_trigger("Ask about the discount order", ("询问",), ("ask",)))
        self.assertTrue(demo_pi.has_trigger("ASK first!", ("询问",), ("ask",)))

        self.assertTrue(demo_pi.has_trigger("Stuck on checkout latency", ("卡住",), ("stuck", "stall")))
        self.assertTrue(demo_pi.has_trigger("STUCK here", ("卡住",), ("stuck", "stall")))
        self.assertTrue(demo_pi.has_trigger("Stall demo: investigate why checkout is slow", ("卡住",), ("stuck", "stall")))
        self.assertTrue(demo_pi.has_trigger("stall the run", ("卡住",), ("stuck", "stall")))

        self.assertTrue(demo_pi.has_trigger("Rework the cart", ("返工",), ("rework",)))
        self.assertTrue(demo_pi.has_trigger("REWORK demo", ("返工",), ("rework",)))

    def test_chinese_triggers(self):
        self.assertTrue(demo_pi.has_trigger("询问折扣顺序后修复 total()", ("询问",), ("ask",)))
        self.assertTrue(demo_pi.has_trigger("卡住演示：调研结账流程为什么慢", ("卡住",), ("stuck", "stall")))
        self.assertTrue(demo_pi.has_trigger("返工演示：先给出不完整的修复", ("返工",), ("rework",)))

    def test_no_false_positives_on_unrelated_words(self):
        for intent in (
            "Complete the task and fix total()",
            "Mask sensitive fields before logging",
            "Install dependencies and run tests",
            "Unstuck the deployment pipeline",
            "Prework cleanup for cart module",
            "The cart total should be price times quantity; fix total()",
            "购物车总价应为单价乘以数量，修复 total()",
            "",
        ):
            self.assertFalse(demo_pi.has_trigger(intent, ("询问",), ("ask",)), intent)
            self.assertFalse(demo_pi.has_trigger(intent, ("卡住",), ("stuck", "stall")), intent)
            self.assertFalse(demo_pi.has_trigger(intent, ("返工",), ("rework",)), intent)


class RpcSmokeTests(unittest.TestCase):
    def _tool_starts(self, events):
        return [e for e in events if e.get("type") == "tool_execution_start"]

    def test_plain_ask_triggers_question_and_submits(self):
        events = run_rpc_prompt("Please ask before fixing total()")
        tools = [e["toolName"] for e in self._tool_starts(events)]
        self.assertIn("ask_user", tools)
        self.assertIn("submit", tools)

    def test_capitalized_stuck_stops_without_submitting(self):
        events = run_rpc_prompt("Stuck on checkout latency")
        tools = [e["toolName"] for e in self._tool_starts(events)]
        self.assertNotIn("ask_user", tools)
        self.assertNotIn("submit", tools)
        self.assertTrue(any(e.get("type") == "agent_settled" for e in events))

    def test_rework_triggers_assumption_branch(self):
        events = run_rpc_prompt("Rework the cart")
        starts = self._tool_starts(events)
        tools = [e["toolName"] for e in starts]
        self.assertNotIn("ask_user", tools)
        self.assertIn("submit", tools)
        self.assertTrue(
            any(e["toolName"] == "log" and e["args"].get("kind") == "assumption" for e in starts)
        )

    def test_task_does_not_trigger_ask(self):
        events = run_rpc_prompt("Complete the task and fix total()")
        starts = self._tool_starts(events)
        tools = [e["toolName"] for e in starts]
        self.assertNotIn("ask_user", tools)
        self.assertIn("submit", tools)
        self.assertFalse(
            any(e["toolName"] == "log" and e["args"].get("kind") == "assumption" for e in starts)
        )

    def test_seeded_chinese_triggers(self):
        ask_tools = [e["toolName"] for e in self._tool_starts(run_rpc_prompt("询问折扣顺序后修复 total()", lang="zh-CN"))]
        self.assertIn("ask_user", ask_tools)
        self.assertIn("submit", ask_tools)

        stuck_tools = [e["toolName"] for e in self._tool_starts(run_rpc_prompt("卡住演示：调研结账流程为什么慢", lang="zh-CN"))]
        self.assertNotIn("submit", stuck_tools)

        rework_starts = self._tool_starts(run_rpc_prompt("返工演示：先给出不完整的修复", lang="zh-CN"))
        self.assertTrue(
            any(e["toolName"] == "log" and e["args"].get("kind") == "assumption" for e in rework_starts)
        )


if __name__ == "__main__":
    unittest.main()
