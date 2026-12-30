from pathlib import Path
import unittest

from menu_availability import analyze, read_trace, sample


class MenuAvailability(unittest.TestCase):
    def test_idle_and_two_recoveries(self):
        rows = [(i / 20, 4 + int(i >= 7), int(i in (7, 8, 12)), 17 + int(i >= 9),
                 i not in (7, 8, 12), False) for i in range(300)]
        self.assertEqual(analyze(rows, "direct"),
                         dict(samples=300, view_only=3, interruptions=2,
                              route_changes=1, frames=1, max_gap_ms=50))

    def test_no_signoff_on_disconnected_or_unobserved_page(self):
        rows = [(i / 20, 5, 0, 12, True, True) for i in range(300)]
        self.assertEqual(analyze(rows, "select")["interruptions"], 0)
        for bad in [rows[:50], rows[1:2] + rows[30:], rows[::-1],
                    [(t, r, 1, f, False, False) for t, r, _, f, _, _ in rows],
                    [*rows[:20], (1., 5, 0, 9, True, True), *rows[21:]]]:
            with self.assertRaises(ValueError):
                analyze(bad, "select")
        with self.assertRaises(ValueError):
            analyze(rows, "direct")
        for key in ("viewer", "game_hooked", "phone_visible"):
            with self.assertRaises(ValueError):
                sample(0, dict(viewer=True, game_hooked=True, phone_visible=True,
                               route_id=5, frames=12, menu_touch=True,
                               tap_select=True, view_only=False) | {key: False})

    def test_reproduce_sunshine_windows(self):
        docs = Path(__file__).resolve().parents[2] / "docs"
        for name, mode, expected in [
                ("stock", "select", dict(samples=291, view_only=57, interruptions=11,
                                         route_changes=10, frames=10, max_gap_ms=71)),
                ("touch", "direct", dict(samples=287, view_only=3, interruptions=3,
                                         route_changes=0, frames=0, max_gap_ms=80))]:
            with self.subTest(name=name):
                rows = read_trace(docs / f"sunshine-{name}.csv")
                self.assertEqual(analyze(rows, mode), expected)
