"""Replay the patched catalog scripts without a game, live accounts or ViceNet services."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

MOD = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(MOD / "sdk"))
import build_vicenet

CATALOG = os.environ.get("IFRUIT_VICENET_CATALOG")
LUAU = os.environ.get("IFRUIT_LUAU")


@unittest.skipUnless(CATALOG and LUAU, "set IFRUIT_VICENET_CATALOG and IFRUIT_LUAU")
class ViceNetScripts(unittest.TestCase):
    def test_scripts(self):
        for version in ("2.2.3", "2.2.40", "2.3.2"):
            with self.subTest(version=version):
                self.replay(version)

    def replay(self, version):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_vicenet.prepare_source(Path(CATALOG), root, version)
            source = root / "vicenet"
            screen = (source / "scripts/lib/vicenet_phone_screen.luau").read_text()
            sdk = (MOD / "src/vise/ifruit_phone.luau").read_text()
            touch = (source / "tests/phone_touch.luau").read_text()
            touch = touch.replace("-- INSERT SDK", sdk).replace("-- INSERT SCRIPT", screen)
            (root / "touch.luau").write_text(touch)
            subprocess.run([LUAU, root / "touch.luau"], check=True)
            if version == "2.2.3":
                return
            # The port writes the UI script at launch. Leave room in its fixed
            # buffer for the generated version, session and mailbox header.
            port = (source / "port/vicenet.cpp").read_text()
            self.assertIn(f'#define VN_VERSION "{version}-pengvin.1"', port)
            writer = port.split("void uiWriteScript() {", 1)[1]
            ui = writer.split('R"LUA(', 1)[1].split(')LUA"', 1)[0]
            self.assertLess(len(ui.encode()) + 512, 20000)
            alerts = (MOD / "tests/vicenet_alerts.luau").read_text().replace("-- INSERT UI", ui)
            (root / "alerts.luau").write_text(alerts)
            subprocess.run([LUAU, root / "alerts.luau"], check=True)


if __name__ == "__main__":
    unittest.main()
