#!/usr/bin/env python3
"""A scripted ACP agent for tests: speaks ACP v1 on stdio and uses Theorize's MCP tools
over HTTP, like a real coding agent would, but deterministically.

A prompt containing `doc=<path>` makes it, in order:
  plan → "Looking at F" → inspect_object F → propose_edit (2 hunks) → run_document
  → (if the prompt says "write") ask permission and write notes.txt over fs/write_text_file
  → a final message, then end the turn.
"""

import json
import re
import sys
import threading
import urllib.request

out_lock = threading.Lock()
next_id = [1000]
waiting = {}
mcp = {}


def send(msg):
    with out_lock:
        sys.stdout.write(json.dumps(msg) + "\n")
        sys.stdout.flush()


def request(method, params):
    next_id[0] += 1
    i = next_id[0]
    ev = threading.Event()
    waiting[i] = [ev, None]
    send({"jsonrpc": "2.0", "id": i, "method": method, "params": params})
    ev.wait(120)
    return waiting.pop(i)[1]


def update(session, u):
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": session, "update": u}})


def say(session, text):
    update(session, {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}})


def mcp_call(method, params, notify=False):
    body = {"jsonrpc": "2.0", "method": method, "params": params}
    if not notify:
        next_id[0] += 1
        body["id"] = next_id[0]
    headers = {"Content-Type": "application/json", "Accept": "application/json, text/event-stream"}
    headers.update(mcp["headers"])
    if "sid" in mcp:
        headers["Mcp-Session-Id"] = mcp["sid"]
    req = urllib.request.Request(mcp["url"], data=json.dumps(body).encode(), headers=headers, method="POST")
    with urllib.request.urlopen(req, timeout=300) as r:
        mcp["sid"] = r.headers.get("Mcp-Session-Id", mcp.get("sid"))
        data = r.read()
    return json.loads(data) if data else None


def tool(name, args):
    r = mcp_call("tools/call", {"name": name, "arguments": args})
    res = r["result"]
    text = "\n".join(c.get("text", "") for c in res.get("content", []) if c.get("type") == "text")
    return res, text


def run_turn(rid, params):
    session = params["sessionId"]
    prompt = " ".join(b.get("text", "") for b in params["prompt"] if b.get("type") == "text")
    m = re.search(r"doc=([\w./-]+\.md)", prompt)
    if not m:
        say(session, "Tell me which scratchpad with doc=<path>.")
        send({"jsonrpc": "2.0", "id": rid, "result": {"stopReason": "end_turn"}})
        return
    doc = m.group(1)
    update(session, {"sessionUpdate": "plan", "entries": [
        {"content": "inspect F", "priority": "high", "status": "in_progress"},
        {"content": "propose a claim", "priority": "high", "status": "pending"},
        {"content": "run the scratchpad", "priority": "medium", "status": "pending"},
    ]})
    say(session, "Looking at F. ")
    mcp_call("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "mock-agent", "version": "1"}})
    mcp_call("notifications/initialized", {}, notify=True)
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "inspect F", "kind": "read", "status": "in_progress",
                     "rawInput": {"doc": doc, "object": "F"}})
    res, text = tool("inspect_object", {"doc": doc, "object": "F"})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "failed" if res.get("isError") else "completed",
                     "content": [{"type": "content", "content": {"type": "text", "text": text[:400]}}]})
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "t2", "title": "propose a claim", "kind": "edit", "status": "in_progress"})
    _, body = tool("read_document", {"doc": doc})
    heading = next((l for l in body.splitlines() if l.startswith("# ")), "# Hopf")
    res, text = tool("propose_edit", {"doc": doc, "summary": "add a note and a claim", "rationale": "the trace of J at the origin is 2μ",
                                      "edits": [
                                          {"insert_after": heading + "\n", "text": "\nNote from the agent: the origin loses stability at μ = 0.\n"},
                                          {"append": "\n```th\ncheck tr(jacobian(F, (0, 0))) ~= 2*mu \"agent: trace is 2μ\"\n```\n"},
                                      ]})
    pid = (res.get("structuredContent") or {}).get("proposal") or (re.search(r"pr_\w+", text) or [None])[0]
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "t2", "status": "completed",
                     "content": [{"type": "content", "content": {"type": "text", "text": text[:400]}}]})
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "t3", "title": "run the scratchpad", "kind": "execute", "status": "in_progress"})
    res, text = tool("run_document", {"doc": doc})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "t3", "status": "completed",
                     "content": [{"type": "content", "content": {"type": "text", "text": text[:600]}}]})
    if "write" in prompt:
        r = request("session/request_permission", {"sessionId": session,
            "toolCall": {"toolCallId": "t4", "title": "Write notes.txt", "kind": "edit", "rawInput": {"path": "notes.txt"}},
            "options": [{"optionId": "ok", "name": "Allow", "kind": "allow_once"}, {"optionId": "no", "name": "Reject", "kind": "reject_once"}]})
        chosen = ((r or {}).get("result") or {}).get("outcome", {})
        if chosen.get("optionId") == "ok":
            w = request("fs/write_text_file", {"sessionId": session, "path": "notes.txt", "content": "notes from the agent\n"})
            say(session, f"Wrote notes.txt ({'ok' if 'result' in (w or {}) else (w or {}).get('error', {}).get('message')}). ")
        else:
            say(session, "Skipped writing notes. ")
    say(session, f"Proposed {pid}. Done.")
    send({"jsonrpc": "2.0", "id": rid, "result": {"stopReason": "end_turn"}})


def main():
    for line in sys.stdin:
        msg = json.loads(line)
        if "method" not in msg:
            w = waiting.get(msg.get("id"))
            if w:
                w[1] = msg
                w[0].set()
            continue
        m, p, i = msg["method"], msg.get("params", {}), msg.get("id")
        if m == "initialize":
            send({"jsonrpc": "2.0", "id": i, "result": {"protocolVersion": 1, "agentInfo": {"name": "mock-agent", "version": "1.0"},
                  "agentCapabilities": {"mcpCapabilities": {"http": True, "sse": False}, "promptCapabilities": {}}, "authMethods": []}})
        elif m == "session/new":
            server = p["mcpServers"][0]
            mcp["url"] = server["url"]
            mcp["headers"] = {h["name"]: h["value"] for h in server.get("headers", [])}
            send({"jsonrpc": "2.0", "id": i, "result": {"sessionId": "mock-1"}})
        elif m == "session/prompt":
            threading.Thread(target=run_turn, args=(i, p), daemon=True).start()
        elif m == "session/cancel":
            pass
        elif i is not None:
            send({"jsonrpc": "2.0", "id": i, "error": {"code": -32601, "message": f"unknown {m}"}})


if __name__ == "__main__":
    main()
