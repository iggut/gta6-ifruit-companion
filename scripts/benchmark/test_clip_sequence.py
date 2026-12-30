import unittest

try:
    import numpy as np
    import PIL
except ModuleNotFoundError as error:
    raise unittest.SkipTest("Native camera comparison needs NumPy and Pillow") from error

from clip_sequence import sequence


class ReplaySequence(unittest.TestCase):
    def setUp(self):
        self.ref = np.array([divmod(i, 256) for i in range(300)], dtype=np.uint8)

    def test_initial_jump_then_continuous_across_loop(self):
        result = sequence(self.ref, self.ref[[295, 297, 298, 299, 0, 1]])
        self.assertEqual(result, dict(opening_step=2, longest_run=5, ties=0, repeats=0, jumps=1,
                                      worst_mean_error=0.0))

    def test_frozen_pictures_and_skipped_frames_break_run(self):
        result = sequence(self.ref, self.ref[[0, 1, 1, 1, 4, 5, 6]])
        self.assertEqual((result["longest_run"], result["repeats"], result["jumps"]), (3, 2, 1))

    def test_ambiguous_picture_cannot_extend_run(self):
        self.ref[90] = self.ref[2]
        result = sequence(self.ref, self.ref[[0, 1, 2, 3, 4]])
        self.assertEqual((result["longest_run"], result["ties"], result["jumps"]), (2, 1, 0))

    def test_large_pixel_difference_does_not_wrap(self):
        result = sequence(self.ref, np.array([[255, 0], [255, 1]], dtype=np.uint8))
        self.assertEqual(result["worst_mean_error"], 127.0)
        self.assertEqual(result["longest_run"], 2)

    def test_missing_reference_or_recording(self):
        for source, movie in [(self.ref[:299], self.ref), (self.ref, self.ref[:1])]:
            with self.assertRaises(ValueError):
                sequence(source, movie)
