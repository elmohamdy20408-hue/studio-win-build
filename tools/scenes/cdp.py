#!/usr/bin/env python3
"""Minimal Chrome DevTools Protocol client (stdlib only).

Why this exists: Chrome's --screenshot flag returns an opaque PNG, so a scene
cannot keep its transparency that way. Page.captureScreenshot with
omitBackground=True is the only path that gives real alpha, and it needs a
DevTools websocket. No third-party packages, so the socket and frames are
hand-rolled here.
"""
import base64, json, os, socket, struct, subprocess, time, urllib.request


class WS:
    def __init__(self, url, timeout=30):
        _, rest = url.split("://", 1)
        hostport, path = rest.split("/", 1)
        host, port = hostport.split(":")
        self.s = socket.create_connection((host, int(port)), timeout=timeout)
        key = base64.b64encode(os.urandom(16)).decode()
        req = (f"GET /{path} HTTP/1.1\r\nHost: {hostport}\r\nUpgrade: websocket\r\n"
               f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n")
        self.s.sendall(req.encode())
        buf = b""
        while b"\r\n\r\n" not in buf:
            buf += self.s.recv(4096)
        if b"101" not in buf.split(b"\r\n")[0]:
            raise RuntimeError(f"websocket handshake failed: {buf[:200]!r}")
        self.buf = buf.split(b"\r\n\r\n", 1)[1]
        self.next_id = 0

    def send(self, obj):
        data = json.dumps(obj).encode()
        header = bytearray([0x81])
        n = len(data)
        if n < 126:
            header.append(0x80 | n)
        elif n < 65536:
            header.append(0x80 | 126); header += struct.pack(">H", n)
        else:
            header.append(0x80 | 127); header += struct.pack(">Q", n)
        mask = os.urandom(4)
        header += mask
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
        self.s.sendall(bytes(header) + masked)

    def _read(self, n):
        while len(self.buf) < n:
            chunk = self.s.recv(max(65536, n - len(self.buf)))
            if not chunk:
                raise RuntimeError("socket closed")
            self.buf += chunk
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

    def recv(self):
        payload = b""
        while True:
            b0, b1 = self._read(2)
            fin, opcode = b0 & 0x80, b0 & 0x0F
            ln = b1 & 0x7F
            if ln == 126:
                ln = struct.unpack(">H", self._read(2))[0]
            elif ln == 127:
                ln = struct.unpack(">Q", self._read(8))[0]
            if b1 & 0x80:
                mask = self._read(4)
                payload += bytes(b ^ mask[i % 4] for i, b in enumerate(self._read(ln)))
            else:
                payload += self._read(ln)
            if fin:
                if opcode == 0x8:
                    raise RuntimeError("websocket closed by peer")
                return json.loads(payload.decode())

    def call(self, method, params=None, timeout=60):
        self.next_id += 1
        mid = self.next_id
        self.send({"id": mid, "method": method, "params": params or {}})
        t0 = time.time()
        while time.time() - t0 < timeout:
            msg = self.recv()
            if msg.get("id") == mid:
                if "error" in msg:
                    raise RuntimeError(f"{method}: {msg['error']}")
                return msg.get("result", {})
        raise TimeoutError(method)


def find_chrome():
    """Chrome or Edge, whichever the machine has. The app can override with CHROME."""
    import os, shutil, sys
    env = os.environ.get("CHROME")
    if env:
        if os.path.exists(env):
            return env
        raise RuntimeError(f"CHROME points at {env}, which does not exist")
    for name in ("google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "chrome", "msedge"):
        found = shutil.which(name)
        if found:
            return found
    if sys.platform.startswith("win"):
        for base in (os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)"),
                     os.environ.get("ProgramFiles", r"C:\Program Files"),
                     os.environ.get("LOCALAPPDATA", "")):
            for rel in (r"Microsoft\Edge\Application\msedge.exe",
                        r"Google\Chrome\Application\chrome.exe"):
                cand = os.path.join(base, rel)
                if base and os.path.exists(cand):
                    return cand
    raise RuntimeError("no Chrome or Edge found; set CHROME to the browser executable")


def http(url, method="GET"):
    req = urllib.request.Request(url, method=method)
    return json.loads(urllib.request.urlopen(req, timeout=10).read().decode())


class Chrome:
    def __init__(self, chrome):
        import tempfile
        self.port = 9333
        self.profile = tempfile.mkdtemp(prefix="cdp-profile-")
        self.proc = subprocess.Popen([chrome, "--headless=new", "--disable-gpu", "--no-sandbox",
                                      "--hide-scrollbars", "--force-device-scale-factor=1",
                                      f"--remote-debugging-port={self.port}",
                                      f"--user-data-dir={self.profile}", "about:blank"],
                                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(100):
            try:
                http(f"http://127.0.0.1:{self.port}/json/version")
                break
            except Exception:
                time.sleep(0.1)
        else:
            raise RuntimeError("chrome did not open the debugging port")

    def tab(self, url):
        target = http(f"http://127.0.0.1:{self.port}/json/new?{url}", method="PUT")
        ws = WS(target["webSocketDebuggerUrl"])
        ws.call("Page.enable")
        ws.call("Page.navigate", {"url": url})
        time.sleep(0.4)
        return ws

    def close(self):
        try:
            self.proc.terminate(); self.proc.wait(timeout=10)
        except Exception:
            self.proc.kill()


def capture(chrome, url, draws, w, h, outdir, alpha=True, report_js=None):
    """draws: list of JS expressions, one per frame.

    Returns the PNG paths, and the value of `report_js` read from the page once
    the last frame is drawn: that is how a render can say what it actually drew
    with instead of what it asked for.
    """
    ws = chrome.tab(url)
    ws.call("Emulation.setDeviceMetricsOverride",
            {"width": w, "height": h, "deviceScaleFactor": 1, "mobile": False})
    if alpha:
        ws.call("Emulation.setDefaultBackgroundColorOverride",
                {"color": {"r": 0, "g": 0, "b": 0, "a": 0}})
    paths = []
    for i, js in enumerate(draws):
        ws.call("Runtime.evaluate", {"expression": js, "awaitPromise": True})
        shot = ws.call("Page.captureScreenshot",
                       {"format": "png", "omitBackground": alpha,
                        "clip": {"x": 0, "y": 0, "width": w, "height": h, "scale": 1}}, timeout=120)
        p = os.path.join(outdir, f"f{i:02d}.png")
        open(p, "wb").write(base64.b64decode(shot["data"]))
        paths.append(p)
    report = None
    if report_js:
        try:
            answer = ws.call("Runtime.evaluate", {"expression": report_js, "returnByValue": True, "awaitPromise": True})
            report = (answer.get("result") or {}).get("value")
        except Exception:
            report = None
    return paths, report
