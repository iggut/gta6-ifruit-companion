#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Host the native relay and a synthetic game during the CI-only iOS simulator test."""

import base64
from contextlib import contextmanager
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import runpy
import socket
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import parse_qs

IOS = Path(__file__).resolve().parents[1]
DEVICES = runpy.run_path(str(IOS.parent / "scripts/check_devices.py"))
DESKTOP = DEVICES["desktop_post"]
ALIAS = "192.168.254.229"
GAME = {"token": "synthetic-game-0123456789", "pin": "0123"}
STATUS = dict(t="status", game_hooked=True, ws=True, phone_visible=True, viewer=True,
              scoped_input=True, frame_routes=True, route_id=42)
# Solid gray, 16 x 32. Add a native IFRT1 route tag after the JPEG SOI.
JPEG = base64.b64decode(
    "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwg"
    "JC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAAgABABAREA/8QAFQABAQAAAAAAAAAAAAAAAA"
    "AAAAb/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/9oACAEBAAA/AI8AAf/Z")
FRAME = JPEG[:2] + b"\xff\xef\x00\x10IFRT1:0000002A" + JPEG[2:]


class Game(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, body, mime="text/plain"):
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def status(self, **extra):
        data = json.dumps({**STATUS, **extra}).encode()
        self.wfile.write(b"\x81\x7e" + len(data).to_bytes(2, "big") + data)

    def expect_story_command(self, **fields):
        # The fixture accepts only a small, masked, final text frame.
        header = self.rfile.read(2)
        if len(header) != 2 or header[0] != 0x81 or not (0x80 < header[1] < 0xfe):
            return False
        key = self.rfile.read(4)
        length = header[1] & 0x7f
        data = self.rfile.read(length)
        if len(key) != 4 or len(data) != length:
            return False
        payload = bytes(b ^ key[i % 4] for i, b in enumerate(data))
        try:
            result = json.loads(payload)
            expected = dict(t="story_call", **fields)
            return result == expected and all(type(result[key]) is type(value) for key, value in expected.items())
        except ValueError:
            return False

    def story(self):
        self.connection.settimeout(8)
        self.status(story_call_audio_supported=True, story_call=dict(
            id=63, revision=5, name="Simulator", phase="ringing", remaining_ms=3000,
            audio_ready=True, audio_owned=False, audio_routed=False,
            can_answer=True, can_decline=True, can_hangup=False))
        if not self.expect_story_command(action="ready", enabled=True):
            return False
        if not self.expect_story_command(action="decline", call_id=63, revision=5):
            return False
        # Required dialogue can refuse a decline while the original prompt remains live.
        refusal = b'{"t":"error","command":"story_call","error":"call_unavailable"}'
        self.wfile.write(bytes([0x81, len(refusal)]) + refusal)
        if not self.expect_story_command(action="decline", call_id=63, revision=5):
            return False
        with self.server.lock:
            self.server.story_phase = "done"
        self.connection.settimeout(None)
        self.status(story_call_audio_supported=True)
        return True

    def do_GET(self):
        if self.headers.get("Authorization") != "Bearer {token}:{pin}".format(**GAME):
            return self.send_error(403)
        if self.path == "/internal/android":
            return self.reply(b"0")
        if self.path == "/api/status":
            return self.reply(json.dumps(STATUS).encode(), "application/json")
        try:
            if self.path == "/api/ws" and self.headers.get("Upgrade", "").lower() == "websocket":
                key = self.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
                self.protocol_version = "HTTP/1.1"
                self.send_response(101)
                self.send_header("Upgrade", "websocket")
                self.send_header("Connection", "Upgrade")
                self.send_header("Sec-WebSocket-Accept", base64.b64encode(hashlib.sha1(key.encode()).digest()).decode())
                self.end_headers()
                with self.server.lock:
                    armed = self.server.story_phase == "armed"
                    if armed:
                        self.server.story_phase = "running"
                if armed:
                    if not self.story():
                        return
                else:
                    self.status()
                self.rfile.read(1)  # Keep the socket live until revocation.
            elif self.path == "/stream":
                self.send_response(200)
                self.send_header("Content-Type", "multipart/x-mixed-replace; boundary=frame")
                self.send_header("X-iFruit-Framing", "jpeg-v1")
                self.end_headers()
                part = b"--frame\r\nContent-Type: image/jpeg\r\nContent-Length: %d\r\n\r\n" % len(FRAME)
                for _ in range(200):
                    self.wfile.write(part + FRAME + b"\r\n")
                    time.sleep(0.1)
            else:
                self.send_error(404)
        except OSError:
            pass  # Expected when the relay detaches the revoked client.

    def do_POST(self):
        # Separate test controls on 127.0.0.1, never on the relay's TLS port.
        if self.headers.get("X-iFruit-Simulator") != "1" or self.headers.get("Origin"):
            return self.send_error(403)
        with self.server.lock:
            if self.path == "/link" and self.server.completed < 2:
                self.server.restart()
            elif self.path == "/peer" and self.server.completed == 1 and not self.server.primary:
                [primary] = DESKTOP(self.server.desktop, "/devices")["devices"]
                self.server.primary = primary["id"]
            elif self.path == "/story" and self.server.completed == 1 and not self.server.story_phase:
                self.server.story_phase = "armed"
                return self.reply(b"armed")
            elif self.path == "/revoke":
                port = self.server.desktop
                entries = DESKTOP(port, "/devices")["devices"]
                if self.server.completed == 1:
                    if len(entries) != 2 or not all(item["active"] for item in entries):
                        return self.send_error(409)
                    [entry] = [item for item in entries if item["id"] == self.server.primary]
                else:
                    [entry] = entries
                if entry["name"] == "iPhone" and entry["active"]:
                    DEVICES["revoke"](port, entry["id"])
                    self.server.completed += 1
                    return self.reply(entry["id"].encode())
                return self.send_error(409)
            else:
                return self.send_error(400)
            port = self.server.desktop
            link = DESKTOP(port, "/android-link", DESKTOP(port, "/secure-qr"))
            expected = f"https://{self.server.host}:{self.server.mobile}"
            if parse_qs(link.query)["host"] == [expected]:
                return self.reply(link.geturl().encode())
            self.send_error(400)


@contextmanager
def fixture(exe, host):
    if host not in ("127.0.0.1", ALIAS):
        raise ValueError("Expected a test loopback address")
    with ThreadingHTTPServer(("127.0.0.1", 0), Game) as game:
        game.lock = threading.Lock()
        game.host = host
        game.completed = 0
        game.primary = None
        game.story_phase = None
        with socket.socket() as probe:
            probe.bind((host, 0))
            game.mobile = probe.getsockname()[1]
        relay = None

        def stop():
            if relay is not None:
                relay.terminate()
                relay.wait(timeout=5)
                relay.stdin.close()
                relay.stderr.close()

        def restart():
            # A fresh directory rotates the actual relay leaf on the same IP:port.
            nonlocal relay
            stop()
            config = Path(tempfile.mkdtemp(dir=exe.parent)) / "fixture.json"
            config.write_text(json.dumps(GAME))
            cmd = [exe, "--managed", "--address", host, "--config", config, "--desktop-port", "0",
                   "--port", "0", "--vodka-port", str(game.server_port), "--tls-mode", "http"]
            env = dict(os.environ, IFRUIT_NO_BROWSER="1", IFRUIT_ANDROID_PORT=str(game.mobile))
            relay = subprocess.Popen(cmd, stdin=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)
            desktop = re.search(r"Desktop setup http://127\.0\.0\.1:(\d+)", relay.stderr.readline())
            if not desktop or "Android HTTPS listening on" not in relay.stderr.readline():
                raise RuntimeError("Native test relay failed to start")
            game.desktop = int(desktop[1])

        game.restart = restart
        thread = threading.Thread(target=game.serve_forever, daemon=True)
        thread.start()
        try:
            yield game
        finally:
            game.shutdown()
            thread.join()
            stop()


def main():
    if (sys.platform != "darwin" or os.environ.get("GITHUB_ACTIONS") != "true"
            or os.environ.get("IFRUIT_SIMULATOR_TRANSPORT") != "github-hosted"):
        raise SystemExit("CI only. Use bash ios/Checks/simulator.sh for manual simulator tests.")
    route = subprocess.check_output(["/sbin/route", "-n", "get", ALIAS], text=True)
    if not re.search(r"interface:\s+lo0\b", route):
        raise SystemExit("The test address must be on lo0.")
    with tempfile.TemporaryDirectory() as folder:
        exe = Path(folder) / "relay"
        subprocess.run(["go", "build", "-mod=readonly", "-o", exe, "."], check=True,
                       cwd=IOS.parent / "pengvin/ifruit-companion/native")
        with fixture(exe, ALIAS) as game:
            # XcodeGen includes this rendezvous in the test bundle only. No codes
            # or credentials are written to the project, build log or test bundle.
            rendezvous = IOS / "Tests/HostedRelay.json"
            with rendezvous.open("x") as f:
                json.dump(dict(control=game.server_port, mobile=game.mobile), f)
            try:
                subprocess.run(["bash", IOS / "Checks/simulator.sh"], check=True)
                if game.story_phase != "done":
                    raise RuntimeError("Simulator did not register for and decline the story call")
                if game.completed != 3:
                    raise RuntimeError("Simulator did not finish all three relay pairings")
            finally:
                rendezvous.unlink()


if __name__ == "__main__":
    main()
