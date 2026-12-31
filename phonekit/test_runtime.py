# SPDX-License-Identifier: GPL-3.0-or-later
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from adapter import ENTRY, HERE, runtime


@unittest.skipUnless(
    os.getenv("IFRUIT_KIT_SOURCE"), "requires the pinned phone-kit source"
)
class RuntimeTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(os.environ["IFRUIT_KIT_SOURCE"]).resolve()
        self.folder = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def cli(self, action, success):
        p = subprocess.run(
            [
                sys.executable,
                HERE / "adapter.py",
                action,
                "--source",
                self.root,
                "--scripts",
                self.folder,
            ],
            capture_output=True,
            check=False,
        )
        self.assertEqual(p.returncode == 0, success, p.stderr)

    def test_install_and_removal_preserve_local_changes(self):
        path = self.folder / ENTRY
        self.cli("install", True)
        body = path.read_bytes()
        path.write_text("local edit")
        self.cli("remove", False)
        self.cli("install", False)
        self.assertEqual(path.read_text(), "local edit")
        path.write_bytes(body)
        self.cli("remove", True)
        self.assertFalse(path.exists())
        (self.folder / "phone_kit_runtime.luau").write_text("stock")
        self.cli("install", False)
        self.assertFalse(path.exists())

    @unittest.skipUnless(os.getenv("IFRUIT_LUAU"), "requires Luau")
    def test_both_runners_route_to_the_current_drawn_page(self):
        sdk = HERE.parent / "pengvin/ifruit-companion/src/vise/ifruit_phone.luau"
        body = (
            (HERE / "replay.luau")
            .read_text()
            .replace("-- INSERT KIT", runtime(self.root))
        )
        path = self.folder / "run.luau"
        path.write_text(body.replace("-- INSERT SDK", sdk.read_text()))
        subprocess.run([os.environ["IFRUIT_LUAU"], path], check=True)


if __name__ == "__main__":
    unittest.main()
