"""Keep device attribution separate from the relay's disconnect order."""
from copy import deepcopy
import gzip
import json
from pathlib import Path
import tempfile
import unittest

from paired_delivery import analyze, tables

DOCS = Path(__file__).resolve().parents[2] / 'docs'
TRACE = DOCS / 'camera-paired-65.json.gz'


class PairedDeliveryTest(unittest.TestCase):
    def setUp(self):
        with gzip.open(TRACE) as source:
            self.pairs = json.load(source)

    def test_reproduce_both_tables(self):
        with tempfile.TemporaryDirectory() as directory:
            paths = [Path(directory) / f'camera-paired-65{suffix}.csv' for suffix in ['', '-gaps']]
            tables(TRACE, *paths)
            for path in paths:
                self.assertEqual(path.read_bytes(), (DOCS / path.name).read_bytes())
        clips, gaps = analyze(self.pairs)
        self.assertEqual((len(clips), len(gaps)), (12, 15))
        self.assertEqual(sum(c['frames'] for c in clips), 1605)
        self.assertEqual(sum(c['recovered'] for c in clips), 15)
        self.assertEqual(sum(g['overlap_us'] for g in gaps), 4887513)
        self.assertTrue(all(0 < g['overlap_us'] <= g['selection_us'] for g in gaps))

    def test_no_dependence_on_finish_order(self):
        original = analyze(self.pairs)
        for pair in self.pairs:
            pair['reports'].reverse()
        self.assertEqual(original, analyze(self.pairs))
        clips, _ = original
        self.assertEqual([c['sequence'] for c in clips[:6]], [2, 1, 4, 3, None, None])

    def test_ambiguous_match_keeps_movie_timing_without_attributing_writes(self):
        pair = self.pairs[0]
        pair['phones'][1] = dict(pair['phones'][0], phone='REDMAGIC')
        report = deepcopy(pair['reports'][1])
        report['subscription']['sequence'] = 1
        pair['reports'][0] = report
        clips, gaps = analyze([pair])
        self.assertEqual(len(gaps), 4)
        for clip in clips:
            self.assertIsNone(clip['sequence'])
            self.assertIsNone(clip['slow_writes'])
        for gap in gaps:
            self.assertGreater(gap['duration_us'], 250000)
            for field in ['overlap_us', 'selection_us', 'paced', 'replaced', 'stale']:
                self.assertIsNone(gap[field])

    def test_invalid_subscription_and_frame_coverage(self):
        for key, value in [('sequence', 3), ('evicted', 1), ('writes_evicted', 1),
                           ('adaptive', False), ('sharing_enabled', True), ('guard_enabled', True)]:
            pair = deepcopy(self.pairs[0])
            pair['reports'][0]['subscription'][key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                analyze([pair])
        pair = self.pairs[0]
        report = pair['reports'][0]
        index = next(i for i, (_, kind) in enumerate(report['decisions']) if kind == 'replaced')
        for field in ('decision_us', 'decisions'):
            del report[field][index]
        with self.assertRaisesRegex(ValueError, 'Missing decision'):
            analyze([pair])

    def test_reject_mismatched_pair(self):
        pair = self.pairs[0]
        pair['phones'][1]['desktop'].pop()
        with self.assertRaisesRegex(ValueError, 'desktop observations'):
            analyze([pair])
        pair['phones'][0]['desktop'].pop()
        pair['reports'][1]['decisions'].clear()
        with self.assertRaisesRegex(ValueError, 'subscription match'):
            analyze([pair])
