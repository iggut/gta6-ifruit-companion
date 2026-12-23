import unittest
import e2e


class DeviceTests(unittest.TestCase):
    def test_swipe_starts_in_rendered_phone_on_foldable(self):
        for rect, expected_x in [((0, 0, 1080, 2520), 27), ((0, 0, 2160, 1920), 624)]:
            x, y, end, end_y = e2e.swipe_path(rect)
            self.assertEqual(x, expected_x)
            self.assertEqual(y, rect[3] // 2)
            self.assertEqual(y, end_y)
            self.assertGreater(end - x, 300)

    def test_background_and_standby_must_not_be_swiped(self):
        for dump in ('<hierarchy/>', '<hierarchy><node resource-id="com.gta6.ifruit:id/standby"/></hierarchy>'):
            self.assertIsNone(e2e.live_bounds(dump))
        self.assertEqual(e2e.live_bounds('<hierarchy><node resource-id="com.gta6.ifruit:id/stream" bounds="[4,8][1080,2520]"/><node resource-id="com.gta6.ifruit:id/handle"/></hierarchy>'), (4,8,1080,2520))

class GalleryTests(unittest.TestCase):
    def test_blank_transition_and_placeholder_are_not_a_photo(self):
        try:
            from PIL import Image
        except ImportError:
            self.skipTest("Pillow required")
        panel = Image.new('RGB', (512, 1024), (244, 243, 248))
        self.assertFalse(e2e.gallery_photo(panel))
        panel.paste(e2e.PLACEHOLDER_GREY, (34, 43, 478, 544))
        self.assertFalse(e2e.gallery_photo(panel))
        panel.paste((20, 40, 60), (34, 43, 256, 544))
        self.assertTrue(e2e.gallery_photo(panel))
