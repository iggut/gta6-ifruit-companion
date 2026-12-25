#!/usr/bin/env python3
"""Exercise a running ASI with a disposable save and loopback-only relay.

Creates a photo in the test save. Requires Pillow, Node 22+ and zbarimg. Run during
loading or in free roam with the phone closed and the game focused.
"""

import io
import json
import os
import subprocess
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path

from PIL import Image, ImageChops

ADMIN = "http://127.0.0.1:18767"
RELAY = "http://127.0.0.1:8768"
ROOT = Path(__file__).resolve().parents[3]


def request(path, headers=None, post=False):
    req = urllib.request.Request(
        path, headers=headers or {}, data=b"" if post else None
    )
    try:
        return urllib.request.urlopen(req, timeout=10)
    except urllib.error.HTTPError as err:
        return err


def pair():
    assert request(RELAY + "/api/status").status in (401, 403)
    assert request(ADMIN + "/qr", post=True).status == 403
    png = request(ADMIN + "/qr", {"Origin": ADMIN, "X-iFruit-Setup": "1"}, True).read()
    url = (
        subprocess.check_output(["zbarimg", "--quiet", "--raw", "-"], input=png)
        .decode()
        .strip()
    )
    assert url.startswith(RELAY + "/setup#")
    headers = {"Authorization": "Pair " + url.split("#")[1]}
    creds = json.load(request(RELAY + "/pair", headers, True))
    assert request(RELAY + "/pair", headers, True).status == 403
    apk = ROOT / "pengvin/ifruit-companion/native/assets/iFruitCompanion.apk"
    assert request(RELAY + "/iFruitCompanion.apk").read() == apk.read_bytes()
    return {"X-iFruit-Token": creds["token"], "X-iFruit-Pin": creds["pin"]}


def wait(condition, timeout=5):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if condition():
            return
        time.sleep(0.05)
    raise TimeoutError(condition)


class Viewer:
    def __init__(self, headers):
        self.headers = headers
        self.image = None
        self.count = 0
        self.stop = False
        self.reader = threading.Thread(target=self.stream, daemon=True)
        self.reader.start()

    def stream(self):
        with request(RELAY + "/stream", self.headers) as response:
            assert response.status == 200
            while not self.stop:
                line = response.readline()
                if not line:
                    return
                if line.lower().startswith(b"content-length:"):
                    size = int(line.split(b":")[1])
                    assert 0 < size < 4_000_000
                    while response.readline().strip():
                        pass
                    image = Image.open(io.BytesIO(response.read(size))).convert("RGB")
                    assert image.size == (512, 1024)
                    self.image = image
                    self.count += 1


def main():
    headers = pair()
    print("QR, one-use ticket, authentication and signed APK passed")

    def status():
        return json.load(request(RELAY + "/api/status", headers))

    def post(path):
        with request(RELAY + "/api/" + path, headers, True) as response:
            assert response.status == 200, (path, response.read())
            return json.load(response)

    def tap(x, y):
        for down in (1, 0):
            assert post(f"touch?x={x / 512}&y={y / 1024}&down={down}")["touch"]
            time.sleep(0.09)

    def wake():
        if not status()["phone_visible"]:
            post("unlock")
            wait(lambda: status()["phone_visible"])
        time.sleep(0.85)

    def stow():
        post("lock")
        wait(lambda: not status()["phone_visible"] and not status()["stowing"], 10)
        time.sleep(0.6)

    s = status()
    assert (
        s["version"] == (Path(__file__).resolve().parents[3] / "VERSION").read_text().strip() and s["third_person_phone"] and s["touch"] and s["ws"]
    )
    if "LARP_PHONE_FPS" in os.environ:
        expected = min(60, max(10, int(os.environ["LARP_PHONE_FPS"])))
        assert s["stream_fps"] == expected
    if not s["game_hooked"]:
        assert request(RELAY + "/api/unlock", headers, True).status == 503
        wait(lambda: status()["game_hooked"], 150)
    subprocess.run(
        ["node", Path(__file__).with_name("websocket.cjs")],
        input=json.dumps(headers).encode(),
        check=True,
        timeout=10,
    )
    assert status()["stream_fps"] == 24
    post("config?fps=30&quality=78")
    viewer = Viewer(headers)
    wait(lambda: status()["viewer"])
    try:
        wake()
        wait(lambda: viewer.count >= 1)
        print("Live phone and wake passed")
        tap(93, 493)
        wait(lambda: status()["camera"])
        time.sleep(0.6)
        start = viewer.count
        wait(lambda: viewer.count >= start + 8)
        assert viewer.image.crop((0, 512, 512, 1024)).convert("L").getextrema()[1] < 25
        post("look?dx=7&dy=-2")
        for action in ["zoom_in", "light", "selfie", "take", "exit"]:
            # The game saves the photo before accepting Back.
            time.sleep(2.5 if action == "exit" else 1)
            post("camera?action=" + action)
        wait(lambda: not status()["camera"])
        print("Camera by touch, live viewfinder and camera requests passed")
        time.sleep(1)
        stow()
        wake()
        tap(410, 493)
        time.sleep(1.3)
        before = viewer.image
        lo, hi = before.crop((64, 164, 444, 445)).convert("L").getextrema()
        assert hi - lo > 20 and min(before.getpixel((256, 620))) > 230
        for y in range(80, 19, -5):
            post(f"touch?x=0.4&y={y / 100}&down={int(y > 20)}")
            time.sleep(0.03)
        time.sleep(0.8)
        delta = ImageChops.difference(before, viewer.image).convert("L")
        assert sum(delta.histogram()[25:]) > 512 * 1024 // 5
        print("Gallery photo content and scrolling passed")
        stow()
        wake()
        stow()
        print("Multi-level stow, wake and stow passed", viewer.count, "JPEGs")
        wake()
        viewer.stop = True
        viewer.reader.join(timeout=4)
        wait(lambda: not status()["viewer"])
        viewer = Viewer(headers)
        wait(lambda: status()["viewer"])
        wake()
        wait(lambda: viewer.count > 0)
        post("input/seq?keys=RIGHT,LEFT&replace=1")
        time.sleep(0.7)
        post("input?btn=B&ms=75")
        wait(lambda: not status()["phone_visible"])
        print("Reconnect, queued buttons and Back passed")
    finally:
        viewer.stop = True
        post(f"config?fps={s['stream_fps']}&quality={s['jpeg_quality']}")


if __name__ == "__main__":
    main()
