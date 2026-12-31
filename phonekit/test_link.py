# SPDX-License-Identifier: GPL-3.0-or-later
"""A fresh local renderer process, no game or paired handset required."""

import json
import os
import shlex
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

from adapter import HERE


@unittest.skipUnless(
    os.getenv("IFRUIT_KIT_SOURCE"), "requires local phone-kit checkout"
)
class RendererLink(unittest.TestCase):
    def test_clean_shutdown_after_game_exit(self):
        for pengvin in [True, False]:
            with self.subTest(pengvin=pengvin), tempfile.TemporaryDirectory() as tmp:
                self.roundtrip(pengvin, Path(tmp))

    def roundtrip(self, pengvin, root):
        source = Path(os.environ["IFRUIT_KIT_SOURCE"])
        env = root / "launch.env"
        cmd = [
            sys.executable,
            HERE / "adapter.py",
            "run",
            "--source",
            source,
            "--scripts",
            root,
            "--env",
            env,
            "--apps",
            source / "docs/gallery",
        ]
        if pengvin:
            cmd.append("--pengvin")
        with subprocess.Popen(
            cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
        ) as child:
            try:
                for _ in range(120):
                    if child.poll() is not None or env.is_file() and env.stat().st_size:
                        break
                    time.sleep(0.1)
                self.assertEqual(env.stat().st_mode & 0o777, 0o600)
                (spec,) = shlex.split(env.read_text())
                endpoint, tag_text = spec.removeprefix("IFRUIT_PHONE_KIT=").rsplit(
                    ":", 1
                )
                tag = tag_text.encode()
                with socket.socket(
                    socket.AF_UNIX if pengvin else socket.AF_INET, socket.SOCK_DGRAM
                ) as client:
                    if pengvin:
                        client.bind(endpoint + ".game")
                        client.connect(endpoint)
                    else:
                        client.connect(("127.0.0.1", int(endpoint)))
                    client.settimeout(8)
                    client.send(b"x" * 64 + b'{"t":"hello"}')
                    with self.assertRaises(TimeoutError):
                        client.settimeout(0.15)
                        client.recv(2200)
                    client.settimeout(8)
                    client.send(tag + b'{"t":"hello"}')
                    self.assertEqual(json.loads(client.recv(2200)[64:])["t"], "apps")
                    client.send(tag + b'{"t":"open","app":"gallery","session":4}')
                    frame = json.loads(client.recv(2200)[64:])
                    self.assertEqual((frame["t"], frame["session"]), ("frame", 4))
                    self.assertTrue((root / frame["path"]).is_file())
                    client.send(tag + b'{"t":"close","session":4}')
                time.sleep(0.15)
            finally:
                child.terminate()
                output, _ = child.communicate(timeout=10)
            self.assertEqual(child.returncode, 0, output)
            self.assertEqual(list(root.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
