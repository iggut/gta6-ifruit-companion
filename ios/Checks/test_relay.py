#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Exercise the Swift request/response models with a private loopback relay."""

import base64
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import tempfile
from urllib.parse import parse_qs, urlsplit

IOS = Path(__file__).resolve().parents[1]
SCRIPTS = IOS.parent / "scripts"
SETUP = runpy.run_path(str(SCRIPTS / "test-setup.py"))
DEVICES = runpy.run_path(str(SCRIPTS / "check_devices.py"))


def exercise(executable, desktop):
    post = DEVICES["desktop_post"]
    link = post(desktop, "/android-link", post(desktop, "/secure-qr"))
    host = urlsplit(parse_qs(link.query)["host"][0])
    assert host.hostname == "127.0.0.1" and host.scheme == "https"
    # An iPhone addresses the PC over a private network. Simulate its address
    # only in the parser. The transport stays on the fixture's loopback port.
    pretend = "192.168.1.32"
    url = link.geturl().replace("127.0.0.1", pretend)
    origin = f"https://{pretend}:{host.port}"

    def swift(**packet):
        sample = {key: base64.b64encode(val).decode() for key, val in packet.items()}
        raw = json.dumps(dict(sample, link=url)).encode()
        return json.loads(subprocess.run([executable], input=raw, check=True,
                                         stdout=subprocess.PIPE, timeout=10).stdout)

    pair = swift()
    assert pair["method"] == "POST" and pair["url"] == origin + "/pair"
    assert pair["model"] == "iPhone"
    with DEVICES["pinned"](host, pair["certificate"]) as connection:
        connection.request(pair["method"], "/pair", body=b"", headers={
            "Authorization": pair["authorization"], "X-iFruit-Device": pair["model"]})
        response = connection.getresponse()
        assert response.status == 200
        reply = response.read()
    try:
        request = swift(reply=reply)
        assert request["method"] == "GET" and request["url"] == origin + "/api/status"
        [record] = post(desktop, "/devices")["devices"]
        assert record["name"] == "iPhone" and request["reference"] == record["id"][:6]
        with DEVICES["pinned"](host, pair["certificate"]) as connection:
            connection.request(request["method"], "/api/status",
                               headers={"Authorization": request["authorization"]})
            response = connection.getresponse()
            assert response.status == 200
            assert swift(reply=reply, status=response.read())["game"] == "connected"
    finally:
        DEVICES["revoke"](desktop, json.loads(reply)["deviceID"])
    assert DEVICES["android_request"](host, pair["certificate"], request["authorization"]) == 403


def main():
    if not __debug__:
        raise SystemExit("Assertions must be enabled.")
    with tempfile.TemporaryDirectory() as temp, SETUP["driving_game"]() as game:
        folder = Path(temp)
        exe = folder / "ios-probe"
        subprocess.run(["swiftc", "-parse-as-library", IOS / "Sources/Protocol.swift",
                        IOS / "Sources/StoryCallAudio.swift", IOS / "Checks/RelayProbe.swift", "-o", exe], check=True)
        config = folder / "fixture.json"
        config.write_text('{"token":"fixture-0123456789","pin":"0123"}')
        command = [SETUP["RELEASE"] / "ifruit-relay-linux-x86_64", "--managed", "--address",
                   "127.0.0.1", "--config", config, "--desktop-port", "0", "--port", "0",
                   "--vodka-port", str(game.server_port), "--tls-mode", "http"]
        env = dict(os.environ, IFRUIT_NO_BROWSER="1", IFRUIT_ANDROID_PORT=SETUP["port"]())
        with subprocess.Popen(command, stdin=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env) as relay:
            try:
                matches = re.findall(r"127\.0\.0\.1:([0-9]+)", relay.stderr.readline())
                assert len(matches) == 2, "Packaged relay failed to start"
                exercise(exe, int(matches[0]))
            finally:
                relay.terminate()
    print("Swift native pairing, device reference, status and rejection after revocation passed")


if __name__ == "__main__":
    main()
