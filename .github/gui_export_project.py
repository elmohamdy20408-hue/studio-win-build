#!/usr/bin/env python3
"""Make a project with one clip on its timeline, through the app's own MCP
surface, so the window can be opened on it and the export driven by hand."""
import json
import os
import subprocess
import sys


class Mcp:
    def __init__(self, app):
        self.proc = subprocess.Popen([app, "--mcp", "window"], stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                     text=True, encoding="utf-8", errors="replace", bufsize=1)
        self.next_id = 0

    def _send(self, payload):
        self.proc.stdin.write(json.dumps(payload) + "\n")
        self.proc.stdin.flush()

    def request(self, method, params=None):
        self.next_id += 1
        self._send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params or {}})
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise RuntimeError("the MCP server closed its end: " + (self.proc.stderr.read() or "")[:400])
            line = line.strip()
            if not line:
                continue
            try:
                reply = json.loads(line)
            except json.JSONDecodeError:
                continue
            if reply.get("id") == self.next_id:
                return reply

    def call(self, name, arguments):
        reply = self.request("tools/call", {"name": name, "arguments": arguments})
        if "error" in reply:
            raise RuntimeError(f"{name}: {reply['error']}")
        result = reply.get("result", {})
        texts = " ".join(b.get("text", "") for b in result.get("content", []) if b.get("type") == "text")
        if result.get("isError"):
            raise RuntimeError(f"{name}: {texts}")
        return result.get("structuredContent") or {}, texts


def main():
    app = sys.argv[1]
    home = os.environ["USERPROFILE"]
    project = os.path.join(home, "gui-export", "Export Test")
    clip = sys.argv[2]
    mcp = Mcp(app)
    mcp.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                               "clientInfo": {"name": "gui-export", "version": "1"}})
    try:
        structured, text = mcp.call("project_create", {"location": os.path.dirname(project),
                                                       "name": os.path.basename(project),
                                                       "video": "1920x1080 30"})
        print("project_create:", json.dumps(structured)[:200], text[:200])
        path = structured.get("path") or project
        structured, text = mcp.call("media_import", {"path": path, "file": clip})
        print("media_import:", json.dumps(structured)[:200], text[:200])
        media = structured.get("createdId") or structured.get("id") or structured.get("mediaId")
        structured, text = mcp.call("track_add", {"path": path, "bottom": True})
        track = structured.get("createdId") or structured.get("id")
        print("track_add:", json.dumps(structured)[:200], text[:200])
        structured, text = mcp.call("clip_add", {"path": path, "mediaId": media, "trackId": track, "start": 0})
        print("clip_add:", json.dumps(structured)[:200], text[:200])
        print("PROJECT", path)
    finally:
        mcp.proc.terminate()


if __name__ == "__main__":
    main()
