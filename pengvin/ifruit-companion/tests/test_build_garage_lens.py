"""Test Garage Lens version selection and run the optional native card replay."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

TESTS = Path(__file__).resolve().parent
sys.path.insert(0, str(TESTS.parent / "sdk"))
import build_garage_lens as lens


class GarageLensBuilder(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.installed = self.root / "installed"
        (self.installed / "scripts").mkdir(parents=True)
        self.manifest = self.installed / "mod.toml"
        (self.installed / "scripts/GarageLens.luau").write_bytes(b"controller")

    def test_unknown_or_ambiguous_version_never_selects_source(self):
        with patch.object(lens, "extract") as extract:
            for lines in (['version = "0.6.0-pengvin.3"'],
                          [f'version = "{v}"' for v in lens.RELEASES]):
                self.manifest.write_text("\n".join(lines))
                with self.assertRaisesRegex(ValueError, "Expected Garage Lens"):
                    lens.prepare(self.root, self.installed, self.root)
            extract.assert_not_called()

    def test_version_alone_cannot_authorize_a_modified_manifest_or_controller(self):
        for version, pin in lens.RELEASES.items():
            original = f'version = "{version}"\n'
            for changed in ("manifest", "script"):
                with self.subTest(version=version, changed=changed):
                    self.manifest.write_text(original)
                    with tempfile.TemporaryDirectory() as folder:
                        root = Path(folder)
                        source = root / lens.MOD
                        (source / "scripts").mkdir(parents=True)
                        (source / "mod.toml").write_text(original)
                        (source / "scripts/GarageLens.luau").write_bytes(
                            b"controller" if changed == "manifest" else b"other")
                        if changed == "manifest":
                            self.manifest.write_text(original + "enabled = true\n")
                        with patch.object(lens, "extract") as extract:
                            with self.assertRaisesRegex(ValueError, "differs"):
                                lens.prepare(self.root, self.installed, root)
                            extract.assert_called_once_with(self.root, root, *pin)

    def test_no_output_inside_original_or_over_existing_folder(self):
        for output in (self.installed / "new", self.installed):
            with self.assertRaises(ValueError):
                lens.build(self.root / "installed" / "scripts", self.installed, output)
            self.assertEqual(list(self.installed.iterdir()), [self.installed / "scripts"])

    @unittest.skipUnless(os.environ.get("IFRUIT_LENS_CATALOG"), "set IFRUIT_LENS_CATALOG")
    def test_native_cards_on_both_catalog_revisions(self):
        catalog = Path(os.environ["IFRUIT_LENS_CATALOG"]).resolve(strict=True)
        for version, pin in lens.RELEASES.items():
            with self.subTest(version=version), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                fixture = root / "original"
                fixture.mkdir()
                lens.extract(catalog, fixture, *pin)
                lens.prepare(catalog, fixture / lens.MOD, root)
                subprocess.run([
                    "c++", "-std=c++20", "-ffunction-sections", "-fdata-sections",
                    "-Igarage-lens", "-Isdk/pengvin-mod/include", "-Ivise-bridge/sdk/include",
                    TESTS / "garage_lens_rows.cpp", "-Wl,--gc-sections", "-o", "rows",
                ], cwd=root, check=True)
                subprocess.run([root / "rows"], cwd=root, check=True)
