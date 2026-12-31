# SPDX-License-Identifier: GPL-3.0-or-later
"""Exercise phone-kit in an actual sandboxed Chromium using upstream Wallet."""

import os
import tempfile
import unittest
from pathlib import Path

from adapter import Renderer


@unittest.skipUnless(
    os.getenv("IFRUIT_KIT_SOURCE"), "requires local phone-kit checkout"
)
class Adapter(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = Path(os.environ["IFRUIT_KIT_SOURCE"])
        cls.w = (
            cls.root / "examples/dazacode.phone-wallet/scripts/phone_kit/apps/wallet"
        )
        cls.temp = tempfile.TemporaryDirectory()
        cls.testapp = Path(cls.temp.name) / "catalog"
        cls.testapp.mkdir()
        (cls.testapp / "app.json").write_text('{"label":"Catalog"}')
        (cls.testapp / "index.html").write_text("""
        <button id=hit data-sku="15" onclick="this.textContent='Clicked'">Buy</button>
        <button disabled onclick="throw Error('disabled')" id=disabled>Locked</button>
        <button id=modal onclick="document.querySelector('dialog').showModal()">Open</button>
        <dialog><button id=done onclick="this.closest('dialog').close()">Done</button></dialog>
        <input type=range id=slider min=0 max=10 value=2>
        <a href="https://example.com">Outside</a>
        <button id=price data-sku="1" onfocus="this.dataset.sku=2" onclick="this.textContent='Clicked'">Buy</button>
        <label><input type=checkbox id=check><span id=caption>Enable</span></label>""")
        cls.out = []
        cls.render = Renderer(
            cls.root,
            [cls.w, cls.testapp, cls.root / "docs/gallery", Path(__file__).resolve().parent / "fixtures/controls"],
            Path(cls.temp.name),
            cls.out.append,
        )

    @classmethod
    def tearDownClass(cls):
        cls.render.shutdown()
        cls.temp.cleanup()

    def setUp(self):
        self.out.clear()
        self.render.command({"t": "hello"})
        self.assertEqual(
            [v["id"] for v in self.out[-1]["list"]], ["wallet", "catalog", "gallery", "controls"]
        )

    def tearDown(self):
        self.render.command({"t": "close"})

    def open(self, app):
        self.render.command({"t": "open", "app": app, "session": 1})
        # Initialization can change layout during the first screenshot.
        for _ in range(5):
            self.render.paint()
            if self.render.layout:
                break
        self.assertIsNotNone(self.render.layout)
        return self.render.page

    def tap(self, css, revision=None, *, fraction_y=0.5):
        box = self.render.page.locator(css).bounding_box()
        self.render.command(
            {
                "t": "touch",
                "session": 1,
                "revision": revision or self.render.revision,
                "key": "tap",
                "x": round(2 * box["x"] + box["width"]),
                "y": round(2 * (box["y"] + fraction_y * box["height"])),
            }
        )

    def test_gallery_has_a_tile_and_uses_real_sdk_controls(self):
        for tile in self.out[-1]["list"]:
            path = Path(self.temp.name) / tile["icon"]
            self.assertTrue(path.read_bytes().startswith(b"\x89PNG"))
        p = self.open("gallery")
        self.tap(".sv-switch")
        self.assertFalse(p.locator(".sv-switch").is_checked())
        self.render.paint()
        self.tap(".sv-slider")
        self.assertEqual(p.locator(".sv-slider").input_value(), "50")
        self.render.paint()
        self.tap(".sv-tab:last-child")
        self.assertEqual(
            p.locator(".sv-tab:last-child").get_attribute("aria-selected"), "true"
        )

    def test_released_texture_slot_does_not_reuse_wallet_frame_one(self):
        from PIL import Image

        p = self.open("wallet")
        for i in range(8):
            self.tap('[data-dir="-1"]' if i % 2 else '[data-dir="1"]')
            self.render.paint()
            seq = self.render.seq % 8192
            with Image.open(self.render.paths[-1]) as picture:
                self.assertEqual(picture.size, (690 + seq // 128, 1206 + seq % 128))
        self.assertEqual(p.locator("#go-label").inner_text(), "Withdraw $100")
        self.assertFalse(any(e.get("fn") == "money.move" for e in self.out))

    def test_wallet_select_without_charging(self):
        page = self.open("wallet")
        self.assertTrue(any(e.get("fn") == "money.get" for e in self.out))
        self.assertTrue(any(e["t"] == "frame" for e in self.out))
        self.tap('[data-dir="-1"]')
        self.render.paint()
        self.tap('[data-amount="1000"]')
        self.assertEqual(page.locator("#go-label").inner_text(), "Withdraw $1,000")
        self.assertFalse(any(e.get("fn") == "money.move" for e in self.out))

    def select_page(self, html):
        page = self.open("catalog")
        page.evaluate("html => document.body.innerHTML = html", html)
        page.evaluate("""() => {
            window.changes = [];
            document.addEventListener('change', e => changes.push(e.target.selectedIndex));
        }""")
        self.render.paint()
        return page

    def test_select_skips_unavailable_choices(self):
        page = self.select_page("""
            <select id=menu><option>First</option><option disabled>Locked</option>
            <optgroup disabled><option>Locked group</option></optgroup>
            <option hidden>Hidden</option><option>Last</option></select>""")
        self.tap("#menu")
        self.assertEqual(page.evaluate("changes"), [4])
        self.render.paint()
        self.tap("#menu")
        self.assertEqual(page.evaluate("changes"), [4, 0])
        self.render.command({"t": "pad", "b": "left"})
        self.assertEqual(page.evaluate("changes"), [4, 0])
        self.render.command({"t": "pad", "b": "right"})
        self.render.command({"t": "pad", "b": "right"})
        self.assertEqual(page.evaluate("changes"), [4, 0, 4])
        self.render.command({"t": "pad", "b": "a"})
        self.assertEqual(page.evaluate("changes"), [4, 0, 4, 0])
        self.render.command({"t": "pad", "b": "right"})
        self.render.command({"t": "pad", "b": "left"})
        self.assertEqual(page.evaluate("changes"), [4, 0, 4, 0, 4, 0])

    def test_listbox_taps_visible_option(self):
        page = self.select_page("""
            <select id=list size=4><option>First</option><option disabled>Locked</option>
            <option>Third</option><option>Last</option></select>""")
        self.tap("#list", fraction_y=.375)
        self.assertEqual(page.evaluate("changes"), [])
        self.render.paint()
        self.tap("#list", fraction_y=.875)
        self.assertEqual(page.evaluate("changes"), [3])

    def test_same_value_selection_invalidates_tap(self):
        page = self.select_page("""
            <select id=menu><option value=x>First</option><option value=x>Second</option>
            <option>Third</option></select>""")
        page.locator("#menu").evaluate("s => s.selectedIndex = 1")
        self.tap("#menu")
        self.assertEqual(page.evaluate("changes"), [])

    def test_select_multiple_toggles_and_rejects_disabled(self):
        page = self.select_page("""
            <select id=list multiple size=4><option>First</option><option disabled>Locked</option>
            <option>Third</option><option>Last</option></select>""")
        self.tap("#list", fraction_y=0.125)
        self.assertEqual(
            page.locator("#list").evaluate("s => Array.from(s.selectedOptions, o => o.index)"),
            [0],
        )
        self.render.paint()
        self.tap("#list", fraction_y=0.375)
        self.assertEqual(
            page.locator("#list").evaluate("s => Array.from(s.selectedOptions, o => o.index)"),
            [0],
        )
        self.render.paint()
        self.tap("#list", fraction_y=0.625)
        self.assertEqual(
            page.locator("#list").evaluate("s => Array.from(s.selectedOptions, o => o.index)"),
            [0, 2],
        )
        self.render.paint()
        self.tap("#list", fraction_y=0.125)
        self.assertEqual(
            page.locator("#list").evaluate("s => Array.from(s.selectedOptions, o => o.index)"),
            [2],
        )

    def test_scrolled_listbox_invalidates_and_taps_scrolled_option(self):
        page = self.select_page("""
            <select id=list size=3 style="height:90px"><option>One</option><option>Two</option>
            <option>Three</option><option>Four</option><option>Five</option></select>""")
        for _ in range(5):
            self.render.paint()
            if page.evaluate("() => __ifruit.controls()") == self.render.layout:
                break
        else:
            self.fail("Scrolled listbox layout never published")
        rev = self.render.revision
        page.locator("#list").evaluate("s => { s.scrollTop = s.scrollHeight; }")
        self.tap("#list", rev, fraction_y=0.83)
        self.assertEqual(page.evaluate("changes"), [])
        self.render.paint()
        self.assertNotEqual(self.render.revision, rev)
        self.tap("#list", fraction_y=0.83)
        self.assertEqual(page.locator("#list").evaluate("s => s.selectedIndex"), 4)

    def test_details_summary_updates_revision_and_blocks_stale_tap(self):
        page = self.open("catalog")
        page.evaluate("""() => {
            document.body.innerHTML = '<details id=panel><summary id=toggle>More</summary><p>Secret</p></details>';
        }""")
        for _ in range(5):
            self.render.paint()
            if page.evaluate("() => __ifruit.controls()") == self.render.layout:
                break
        else:
            self.fail("Details layout never published")
        rev = self.render.revision
        page.locator("#panel").evaluate("d => { d.open = true; }")
        self.tap("#toggle", rev)
        self.assertTrue(page.locator("#panel").evaluate("d => d.open"))
        self.render.paint()
        self.assertNotEqual(self.render.revision, rev)
        self.tap("#toggle")
        self.assertFalse(page.locator("#panel").evaluate("d => d.open"))

    def test_radio_group_tap_and_label_switch(self):
        page = self.open("catalog")
        page.evaluate("""() => {
            document.body.innerHTML = `
              <label id=l1><input type=radio name=mode id=r1 value=a checked><span id=s1>Alpha</span></label>
              <label id=l2><input type=radio name=mode id=r2 value=b><span id=s2>Beta</span></label>
              <label id=l3><input type=radio name=mode id=r3 value=c disabled><span id=s3>Gamma</span></label>`;
        }""")
        for _ in range(5):
            self.render.paint()
            if page.evaluate("() => __ifruit.controls()") == self.render.layout:
                break
        else:
            self.fail("Radio layout never published")
        self.tap("#s3")
        self.assertTrue(page.locator("#r1").is_checked())
        self.assertFalse(page.locator("#r3").is_checked())
        self.tap("#s2")
        self.assertFalse(page.locator("#r1").is_checked())
        self.assertTrue(page.locator("#r2").is_checked())
        self.render.paint()
        self.tap("#r1")
        self.assertTrue(page.locator("#r1").is_checked())
        self.assertFalse(page.locator("#r2").is_checked())

    def test_focus_changing_action_is_not_a_press(self):
        p = self.open("catalog")
        self.tap("#price")
        self.assertEqual(p.locator("#price").get_attribute("data-sku"), "2")
        self.assertEqual(p.locator("#price").inner_text(), "Buy")

    def test_native_label_targets_checkbox(self):
        p = self.open("catalog")
        self.tap("#caption")
        self.assertTrue(p.locator("#check").is_checked())

    def test_label_retarget_requires_new_frame(self):
        p = self.open("catalog")
        p.evaluate("""document.body.insertAdjacentHTML('afterbegin',
          '<label id="switch" for="a">Option</label><input type=checkbox id=a><input type=checkbox id=b>')""")
        # A layout change during capture can defer publication to the next frame.
        for _ in range(5):
            self.render.paint()
            if p.evaluate("() => __ifruit.controls()") == self.render.layout:
                break
        else:
            self.fail("Label layout never published")
        revision = self.render.revision
        p.locator("#switch").evaluate("label => label.htmlFor = 'b'")
        self.tap("#switch", revision)
        self.assertFalse(p.locator("#b").is_checked())
        self.render.paint()
        self.assertGreater(self.render.revision, revision)
        self.tap("#switch")
        self.assertTrue(p.locator("#b").is_checked())
        self.assertFalse(p.locator("#a").is_checked())

    def test_label_changed_on_focus_does_not_toggle(self):
        p = self.open("catalog")
        p.locator("#check").evaluate("""el => el.onfocus = () => {
          document.querySelector('#caption').textContent = 'Delete';
        }""")
        self.tap("#caption")
        self.assertEqual(p.locator("#caption").inner_text(), "Delete")
        self.assertFalse(p.locator("#check").is_checked())

    def test_live_controls_fixture(self):
        p = self.open("controls")
        for index in (1, 2):
            self.tap(f"section div:nth-child({index}) input", fraction_y=0.25)
            self.render.paint()
        self.assertEqual(p.locator("section output").all_text_contents(), ["25", "75"])
        self.assertLessEqual(
            p.locator("#choiceOut").bounding_box()["y"]
            + p.locator("#choiceOut").bounding_box()["height"],
            603,
        )
        self.tap("label span")
        self.assertEqual(p.locator("label span").inner_text(), "Changed")
        self.assertFalse(p.locator("label input").first.is_checked())
        self.render.paint()
        self.tap("label:last-of-type")
        self.assertTrue(p.locator("label input").last.is_checked())
        self.render.paint()
        self.tap("label span")
        self.assertTrue(p.locator("label input").first.is_checked())
        self.render.paint()
        # First tap on an unfocused dropdown focuses it without changing its value.
        self.tap("#mode")
        self.assertEqual(p.locator("#modeOut").text_content(), "First")
        self.render.paint()
        self.tap("#mode")
        self.assertEqual(p.locator("#modeOut").text_content(), "Last")
        self.render.paint()
        # Tapping the disabled option in the listbox leaves selection unchanged.
        self.tap("#choices", fraction_y=0.375)
        self.assertEqual(p.locator("#choiceOut").text_content(), "None")
        self.render.paint()
        self.tap("#choices", fraction_y=0.875)
        self.assertEqual(p.locator("#choiceOut").text_content(), "Four")

    def test_vertical_slider_uses_visible_direction(self):
        p = self.open("catalog")
        slider = p.locator("#slider")
        slider.evaluate("""el => {
          el.style.cssText = 'position:fixed;top:100px;left:50px;height:160px;writing-mode:vertical-lr';
          el.max = 100;
        }""")
        self.render.paint()
        self.tap("#slider", fraction_y=0.25)
        self.assertEqual(slider.input_value(), "25")
        self.render.paint()
        p.add_style_tag(content="#slider { direction: rtl }")
        self.tap("#slider", fraction_y=0.25)
        self.assertEqual(slider.input_value(), "25")
        self.render.paint()
        self.tap("#slider", fraction_y=0.25)
        self.assertEqual(slider.input_value(), "75")

    def test_replaced_button_modal_disabled_and_slider(self):
        p = self.open("catalog")
        rev = self.render.revision
        p.locator("#hit").evaluate("b => b.replaceWith(b.cloneNode(true))")
        self.tap("#hit", rev)
        self.assertEqual(p.locator("#hit").inner_text(), "Buy")
        self.render.paint()
        self.assertNotEqual(self.render.revision, rev)
        self.tap("#disabled")
        self.tap("#modal")
        self.render.paint()
        self.assertTrue(p.locator("dialog").is_visible())
        self.tap("#hit")
        self.assertEqual(p.locator("#hit").inner_text(), "Buy")
        self.tap("#done")
        self.render.paint()
        self.tap("#slider")
        self.assertEqual(p.locator("#slider").input_value(), "5")
        self.render.paint()
        self.tap("#hit")
        self.assertEqual(p.locator("#hit").inner_text(), "Clicked")

    def test_scope_does_not_cross_app_or_document(self):
        p = self.open("catalog")
        self.assertFalse(
            p.evaluate(
                'async () => {try {await fetch("/apps/wallet/index.html");return true} catch {return false}}'
            )
        )
        self.assertFalse(
            p.evaluate(
                'async () => {try {await fetch("https://example.com");return true} catch {return false}}'
            )
        )
        rev = self.render.revision
        self.render.command({"t": "open", "app": "wallet", "session": 2})
        self.render.paint()
        self.tap('[data-dir="-1"]', rev)
        self.assertEqual(
            self.render.page.locator("#go-label").inner_text(), "Deposit $100"
        )
        self.render.command({"t": "touch", "session": 2, "revision": rev, "key": "a"})
        self.assertFalse(any(e.get("fn") == "money.move" for e in self.out))


if __name__ == "__main__":
    unittest.main()
