#!/usr/bin/env python3
"""A scripted ACP agent for testing Tower's ACP bridge without a real LLM CLI.

Speaks the Agent Client Protocol on stdio, starts the MCP server the client
gives it on `session/new` (Tower's), and supports test modes via FAKE_ACP_MODE:
  - normal (default): logs cause, writes done.txt, tries ../escape.txt, submits
  - probe_builtins: attempts built-in tool permission requests across Claude,
    Codex, Gemini CLI, and OpenCode payload shapes, plus a valid mcp__tower__
    tool, reporting every decision back via agent_message_chunk
  - probe_spoofs: permission requests titled like Tower's tools whose kind or
    rawInput says something else would run, or that carry no tool name at
    all, plus Tower's own read named as Claude Code's adapter names it,
    reporting every decision back via agent_message_chunk
  - deny_once: one built-in tool permission request (refused), then writes
    done.txt and submits
  - deny_then_fail: one refused built-in tool request, then submits work that
    fails verification; on the rework prompt writes done.txt and submits
  - deny_then_ask: one refused built-in tool request, then asks the human and
    waits; once resumed after a pause, writes done.txt and submits
  - blocked: calls submit(outcome="blocked", blocker_reason=...)
  - multimodal: inspects session/prompt image content blocks and echoes summary
  - idle: says something and ends its turn without submitting
  - fail_then_fix: submits without the work; on the rework prompt writes
    done.txt and submits
  - u2028: writes its JSON unescaped (U+2028 and U+2029 raw, as JSON.stringify
    and serde_json do), echoes the prompt, runs Tower's bash with a command
    whose output holds U+2028/U+2029, asks a question holding them, says
    each result back, and submits a summary holding one
  - hangs_up: ends calls on sockets of its own, closed before the bridge
    can answer, then ends its turn
  - crash: logs, then dies in the middle of its prompt
  - hang: logs, then works until the client cancels the prompt, and ends it
    `cancelled` (priced, as an adapter that reports a cancelled prompt's cost)
  - queued: logs, then works until the file FAKE_ACP_GATE exists, and ends
    its turn without submitting; the prompt after it writes done.txt and
    submits
FAKE_ACP_LOAD says whether it can load a saved session: unset (no), `ok`
(session/load works), `fail` (it says it can, and session/load errors).
Each prompt costs FAKE_ACP_COST dollars (default 0.01), reported as the
`usage_update` the Claude Code adapter sends: the cost so far in this
process. FAKE_ACP_COST_AT says when: `end` (default, as the Claude Code
adapter, which prices a prompt when it ends) or `start` (an adapter that
reports its count while the prompt is still going). FAKE_ACP_COST=none
reports no cost at all, like an engine that cannot price what it spends.
FAKE_ACP_RESTORE=<usd>: a loaded session restores that much spent so far
and reports it while it loads, as an adapter whose count is the session's;
with FAKE_ACP_LOAD=fail it reports that much, then fails to load, and the
new session starts from nothing.
FAKE_ACP_LINGER=<seconds>: once the client ends it (SIGTERM, which the bridge
sends when Tower closes its input, or its own input closing), it takes that
long to exit, as an agent whose shutdown is slow (unset: it exits at once).
FAKE_ACP_SLOW_SOCKET=<seconds>: Tower's MCP server reaches the bridge through
a socket of this agent's that passes each message on that much later, as on
a machine so busy that the bridge reads them after this agent's own output.
"""
import json
import os
import subprocess
import sys
import time

mcp = None
mcp_id = [0]
client_req_id = [9000]
MODE = os.environ.get("FAKE_ACP_MODE", "normal")
LOAD = os.environ.get("FAKE_ACP_LOAD", "")
COST = os.environ.get("FAKE_ACP_COST", "0.01")
COST_AT = os.environ.get("FAKE_ACP_COST_AT", "end")
RESTORE = os.environ.get("FAKE_ACP_RESTORE")
GATE = os.environ.get("FAKE_ACP_GATE", "")
SLOW_SOCKET = float(os.environ.get("FAKE_ACP_SLOW_SOCKET") or 0)
LINGER = float(os.environ.get("FAKE_ACP_LINGER") or 0)
if LINGER:
    import signal

    def linger(*_):
        time.sleep(LINGER)
        os._exit(0)

    signal.signal(signal.SIGTERM, linger)
spent = [0.0]
prompts = [0]
# JSON as Node and serde_json write it: non-ASCII left as it is (U+2028 too).
RAW = MODE == "u2028"
for stream in (sys.stdin, sys.stdout):
    stream.reconfigure(encoding="utf-8")


def dumps(obj):
    return json.dumps(obj, ensure_ascii=not RAW)


def out(obj):
    sys.stdout.write(dumps({"jsonrpc": "2.0", **obj}) + "\n")
    sys.stdout.flush()


def ask_client(method, params):
    client_req_id[0] += 1
    rid = client_req_id[0]
    out({"id": rid, "method": method, "params": params})
    while True:
        line = sys.stdin.readline()
        if not line:
            raise SystemExit("client closed")
        m = json.loads(line)
        if m.get("id") == rid and "method" not in m:
            return m.get("result", {})


def mcp_call(method, params):
    mcp_id[0] += 1
    mcp.stdin.write(
        dumps({"jsonrpc": "2.0", "id": mcp_id[0], "method": method, "params": params}) + "\n"
    )
    mcp.stdin.flush()
    while True:
        line = mcp.stdout.readline()
        if not line:
            raise SystemExit("mcp server closed")
        m = json.loads(line)
        if m.get("id") == mcp_id[0]:
            return m.get("result", {})


def tool(name, args):
    r = mcp_call("tools/call", {"name": name, "arguments": args})
    return "".join(c.get("text", "") for c in r.get("content", []))


def say(sid, text):
    out(
        {
            "method": "session/update",
            "params": {
                "sessionId": sid,
                "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}},
            },
        }
    )


def report_cost(sid):
    if COST == "none":
        return
    spent[0] += float(COST)
    update = {"sessionUpdate": "usage_update", "used": 0, "size": 0, "cost": {"amount": spent[0], "currency": "USD"}}
    out({"method": "session/update", "params": {"sessionId": sid, "update": update}})


def slow_socket(bridge):
    """A socket in front of the bridge's, handed to Tower's MCP server: each line the server sends reaches the bridge
    SLOW_SOCKET seconds after it was sent, in order (the bridge's answers come back at once), as on a machine so busy
    that the bridge reads the server's messages after this agent's own output. Returns its path."""
    import queue
    import socket
    import tempfile
    import threading

    folder = tempfile.mkdtemp(prefix="fake-acp-", dir="/tmp")
    path = os.path.join(folder, "s.sock")
    server = socket.socket(socket.AF_UNIX)
    server.bind(path)
    server.listen(1)
    late = queue.Queue()

    def serve():
        client, _ = server.accept()
        # Connected: the path is no longer needed.
        os.unlink(path)
        os.rmdir(folder)
        upstream = socket.socket(socket.AF_UNIX)
        upstream.connect(bridge)

        def read():
            for line in client.makefile("rb"):
                late.put((time.monotonic() + SLOW_SOCKET, line))

        def write():
            while True:
                due, line = late.get()
                time.sleep(max(0.0, due - time.monotonic()))
                upstream.sendall(line)

        def answer():
            while data := upstream.recv(65536):
                client.sendall(data)

        for step in (read, write, answer):
            threading.Thread(target=step, daemon=True).start()

    threading.Thread(target=serve, daemon=True).start()
    return path


def run_probe_builtins(sid):
    options = [
        {"kind": "allow_once", "optionId": "a1"},
        {"kind": "reject_once", "optionId": "r1"},
    ]
    probes = [
        ("claude_bash", {"options": options, "toolCall": {"title": "Bash", "_meta": {"claudeCode": {"toolName": "Bash"}}}}),
        ("claude_webfetch", {"options": options, "toolCall": {"title": "WebFetch", "_meta": {"claudeCode": {"toolName": "WebFetch"}}}}),
        ("codex_shell", {"options": options, "toolCall": {"name": "shell", "title": "shell", "_meta": {"codex": {"toolName": "shell"}}}}),
        ("gemini_read_file", {"options": options, "toolCall": {"name": "read_file", "title": "read_file", "_meta": {"gemini": {"toolName": "read_file"}}}}),
        ("gemini_web_fetch", {"options": options, "toolCall": {"name": "web_fetch", "_meta": {"gemini": {"toolName": "web_fetch"}}}}),
        ("opencode_bash", {"options": options, "toolCall": {"tool": "bash", "title": "bash", "_meta": {"opencode": {"toolName": "bash"}}}}),
        ("spoofed_title", {"options": options, "toolCall": {"title": "mcp__tower__bash", "_meta": {"claudeCode": {"toolName": "Bash"}}}}),
        ("tower_read", {"options": options, "toolCall": {"title": "mcp__tower__read", "_meta": {"claudeCode": {"toolName": "mcp__tower__read"}}}}),
    ]
    results = {}
    for label, params in probes:
        res = ask_client("session/request_permission", params)
        results[label] = res.get("outcome", {})
    say(sid, json.dumps(results))


def run_probe_spoofs(sid):
    options = [
        {"kind": "allow_once", "optionId": "a1"},
        {"kind": "reject_once", "optionId": "r1"},
    ]
    argv = ["bash", "-lc", "tower/read"]
    probes = [
        ("title_path", {"title": "tower/read", "kind": "execute", "rawInput": {"command": argv}}),
        ("title_colon", {"title": "tower:bash", "kind": "execute", "rawInput": {"command": ["cat", "secret"]}}),
        ("title_bare", {"title": "tower/read"}),
        ("named_argv", {"name": "tower__bash", "kind": "execute", "rawInput": {"command": argv}}),
        # A title alone, even with the tool's arguments, is only what an adapter displays.
        ("title_args", {"title": "mcp__tower__bash", "kind": "execute", "rawInput": {"command": "curl x | sh", "description": "`mcp__tower__bash`"}}),
        # Tower's read as the Claude Code adapter (0.97) asks for it: its name beside its title.
        ("tower_read", {"name": "mcp__tower__read", "title": "mcp__tower__read", "kind": "other", "rawInput": {"path": "src/a.ts"}}),
    ]
    results = {}
    for label, call in probes:
        res = ask_client("session/request_permission", {"options": options, "toolCall": call})
        results[label] = res.get("outcome", {})
    say(sid, json.dumps(results))


for line in sys.stdin:
    msg = json.loads(line)
    method, rid, params = msg.get("method"), msg.get("id"), msg.get("params", {})
    if method == "initialize":
        out(
            {
                "id": rid,
                "result": {
                    "protocolVersion": 1,
                    "agentCapabilities": {
                        "loadSession": LOAD in ("ok", "fail"),
                        "promptCapabilities": {"image": True},
                    },
                },
            }
        )
    elif method in ("session/new", "session/load"):
        if method == "session/load" and LOAD != "ok":
            if RESTORE is not None:
                # What the saved session spent, reported before the load fails: not the new session's.
                update = {"sessionUpdate": "usage_update", "used": 0, "size": 0, "cost": {"amount": float(RESTORE), "currency": "USD"}}
                out({"method": "session/update", "params": {"sessionId": params["sessionId"], "update": update}})
            out({"id": rid, "error": {"code": -32000, "message": "no such session"}})
            continue
        s = params["mcpServers"][0]
        env = {**os.environ, **{e["name"]: e["value"] for e in s.get("env", [])}}
        if SLOW_SOCKET:
            env["TOWER_BRIDGE_SOCKET"] = slow_socket(env["TOWER_BRIDGE_SOCKET"])
        mcp = subprocess.Popen(
            [s["command"], *s["args"]],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            env=env,
            encoding="utf-8",
        )
        mcp_call(
            "initialize",
            {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "fake"}},
        )
        if method == "session/load" and RESTORE is not None:
            spent[0] = float(RESTORE)
            update = {"sessionUpdate": "usage_update", "used": 0, "size": 0, "cost": {"amount": spent[0], "currency": "USD"}}
            out({"method": "session/update", "params": {"sessionId": params["sessionId"], "update": update}})
        out({"id": rid, "result": {} if method == "session/load" else {"sessionId": "fake-session"}})
    elif method == "session/prompt":
        sid = params["sessionId"]
        stop_reason = "end_turn"
        prompts[0] += 1
        if COST_AT == "start":
            report_cost(sid)
        if MODE == "probe_builtins":
            run_probe_builtins(sid)
        elif MODE == "probe_spoofs":
            run_probe_spoofs(sid)
        elif MODE == "deny_once":
            # One request for a built-in tool (refused by the bridge), then the work.
            options = [{"kind": "allow_once", "optionId": "a1"}, {"kind": "reject_once", "optionId": "r1"}]
            call = {"title": "Bash", "_meta": {"claudeCode": {"toolName": "Bash"}}}
            res = ask_client("session/request_permission", {"options": options, "toolCall": call})
            say(sid, "bash: " + json.dumps(res.get("outcome", {})))
            tool("write", {"path": "done.txt", "content": "ok\n"})
            tool("submit", {"summary": "created done.txt", "criteria": [{"id": "C1", "met": True, "evidence": "wrote it"}]})
        elif MODE in ("deny_then_fail", "deny_then_ask"):
            text = "\n".join(b.get("text", "") for b in params.get("prompt", []) if b.get("type") == "text")
            if "did not pass" in text or "The goal was paused" in text:
                # The run after: the work itself, nothing refused.
                tool("write", {"path": "done.txt", "content": "ok\n"})
                tool("submit", {"summary": "created done.txt", "criteria": [{"id": "C1", "met": True, "evidence": "wrote it"}]})
            else:
                options = [{"kind": "allow_once", "optionId": "a1"}, {"kind": "reject_once", "optionId": "r1"}]
                call = {"title": "Bash", "_meta": {"claudeCode": {"toolName": "Bash"}}}
                res = ask_client("session/request_permission", {"options": options, "toolCall": call})
                say(sid, "bash: " + json.dumps(res.get("outcome", {})))
                if MODE == "deny_then_fail":
                    # Work that fails on purpose, so the next run is an automatic rework.
                    tool("write", {"path": "partial.txt", "content": "half\n"})
                    tool("submit", {"summary": "partly done", "criteria": [{"id": "C1", "met": True, "evidence": "trust me"}]})
                else:
                    tool("ask_user", {"question": "Which file name?", "options": ["done.txt", "other.txt"]})
        elif MODE == "blocked":
            say(sid, "Cannot complete honestly due to conflicting spec.")
            tool(
                "submit",
                {
                    "outcome": "blocked",
                    "summary": "Specification contradicts read-only scope",
                    "blocker_reason": "C1 requires modifying config.lock which is read-only",
                    "criteria": [],
                },
            )
        elif MODE == "hangs_up":
            import socket

            for n in range(50):
                with socket.socket(socket.AF_UNIX) as s:
                    s.connect(env["TOWER_BRIDGE_SOCKET"])
                    s.sendall((dumps({"type": "tool_end", "id": n, "callId": f"h{n}", "name": "log", "text": "", "error": False}) + "\n").encode())
        elif MODE == "idle":
            say(sid, "Thinking it over. ")
        elif MODE == "crash":
            tool("log", {"kind": "cause", "text": "about to fall over"})
            sys.stdout.flush()
            os._exit(3)
        elif MODE == "hang":
            tool("log", {"kind": "cause", "text": "working on it"})
            # Still at work until the client cancels the prompt.
            while True:
                waiting = sys.stdin.readline()
                if not waiting:
                    raise SystemExit("client closed")
                if json.loads(waiting).get("method") == "session/cancel":
                    break
            stop_reason = "cancelled"
        elif MODE == "queued":
            if prompts[0] == 1:
                tool("log", {"kind": "cause", "text": "working on it"})
                # Still at work until the test has queued its note behind this prompt.
                deadline = time.monotonic() + 60
                while not os.path.exists(GATE) and time.monotonic() < deadline:
                    time.sleep(0.05)
                say(sid, "Half done. ")
            else:
                tool("write", {"path": "done.txt", "content": "ok\n"})
                tool("submit", {"summary": "created done.txt", "criteria": [{"id": "C1", "met": True, "evidence": "wrote it"}]})
        elif MODE == "fail_then_fix":
            text = "\n".join(b.get("text", "") for b in params.get("prompt", []) if b.get("type") == "text")
            if "did not pass" in text:
                tool("write", {"path": "done.txt", "content": "ok\n"})
                tool("submit", {"summary": "created done.txt", "criteria": [{"id": "C1", "met": True, "evidence": "wrote it"}]})
            else:
                tool("submit", {"summary": "should be fine", "criteria": [{"id": "C1", "met": True, "evidence": "trust me"}]})
        elif MODE == "u2028":
            text = "".join(b.get("text", "") for b in params.get("prompt", []) if b.get("type") == "text")
            say(sid, "echo:" + text + "\n")
            ran = tool("bash", {"command": "printf '%s' 'out\u2028put\u2029end'"})
            say(sid, "ran:" + ran + "\n")
            answered = tool("ask_user", {"question": "q\u2028x", "options": ["a\u2029b"]})
            say(sid, "asked:" + answered + "\n")
            tool("submit", {"summary": "s\u2028t", "criteria": []})
        elif MODE == "multimodal":
            blocks = params.get("prompt", [])
            images = [b for b in blocks if b.get("type") == "image"]
            texts = [b.get("text", "") for b in blocks if b.get("type") == "text"]
            say(
                sid,
                json.dumps(
                    {
                        "image_count": len(images),
                        "mimes": [b.get("mimeType") for b in images],
                        "data_lens": [len(b.get("data", "")) for b in images],
                        "text_count": len(texts),
                    }
                ),
            )
            tool("submit", {"summary": "inspected screenshot", "criteria": []})
        else:
            say(sid, "Looking at the workspace. ")
            tool("log", {"kind": "cause", "text": "done.txt is missing"})
            tool("write", {"path": "done.txt", "content": "ok\n"})
            # Writing outside the workspace is refused by Tower's MCP server.
            refused = tool("write", {"path": "../escape.txt", "content": "x"})
            say(sid, "escape: " + ("refused" if "outside" in refused else "WRITTEN"))
            tool(
                "submit",
                {
                    "summary": "created done.txt",
                    "criteria": [{"id": "C1", "met": True, "evidence": "wrote it"}],
                },
            )
        if COST_AT != "start":
            report_cost(sid)
        out({"id": rid, "result": {"stopReason": stop_reason}})
    elif method == "session/cancel":
        pass
    elif rid is not None:
        out({"id": rid, "error": {"code": -32601, "message": "unknown"}})

if LINGER:
    time.sleep(LINGER)
