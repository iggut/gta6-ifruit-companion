from copy import deepcopy
import gzip
import json
from pathlib import Path
import tempfile
import unittest

from camera_window import parse
from camera_window_report import analyze, summarize, table


class WindowTest(unittest.TestCase):
    def test_units_and_omitted_zero(self):
        row = ('0 4096 127.0.0.1:12345 127.0.0.1:54321 uid:123 ino:9 sk:3a <->\n'
               '\t bbr busy:380ms rwnd_limited:352ms(92.6%) notsent:4096 bytes_acked:4000\n')
        self.assertEqual(list(parse(row, ['127.0.0.1'])),
                         [(0, '3a', [4096, 4000, 4096, 0, 0, 380, 352, 0])])
        for bad in (row.splitlines()[0], row.replace('352ms', '352us'),
                    row.replace('sk:', 'id:'), row.replace('127.0.0.1:', '127.0.0.2:')):
            with self.assertRaises(ValueError):
                list(parse(bad, ['127.0.0.1']))

    def fixture(self):
        samples = [
            # poll, before, after, queue, acked, unsent, retrans, window, busy, rwnd, sndbuf
            [1, 0, 2000, 4000, 0, 2000, 0, 65536, 1, 0, 0],
            [2, 50000, 55000, 4000, 0, 2000, 0, 0, 50, 20, 1],
            [3, 100000, 102000, 0, 1100000, 0, 100, 65536, 94, 45, 2],
        ]
        return dict(control=dict(drained_ms=0, blocked_ms=200), last=3,
                    streams={'Fold7': [samples]})

    def test_ack_stall_excludes_poll_uncertainty(self):
        data = self.fixture()
        stats = summarize(data, 'Fold7')
        self.assertEqual(stats['longest_ack_pause_us'], 48000)
        self.assertEqual(stats['hole_us'], 55000)
        self.assertEqual(stats['window_ms'], 45)
        self.assertEqual(stats['min_window'], 0)

    def test_partial_or_ambiguous_capture(self):
        data = self.fixture()
        for key, value in [('drained_ms', 100), ('blocked_ms', 0)]:
            with self.assertRaises(ValueError):
                summarize(dict(data, control=dict(data['control'], **{key: value})), 'Fold7')
        rows, = data['streams']['Fold7']
        for bad in ([], [rows, rows], [rows[:-1]], [rows[::2]], [rows[::-1]]):
            with self.assertRaises(ValueError):
                summarize(dict(data, streams={'Fold7': bad}), 'Fold7')
        for field, value in [(1, 54000), (2, 400000), (4, 1000), (6, -1), (8, 12), (9, 0)]:
            bad = self.fixture()
            bad['streams']['Fold7'][0][-1][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                summarize(bad, 'Fold7')


class WindowReplayTest(unittest.TestCase):
    archive = Path(__file__).resolve().parents[2] / 'docs' / 'camera-window.json.gz'

    def setUp(self):
        with gzip.open(self.archive) as stream:
            self.entries = json.load(stream)

    def test_bound_uses_each_socket_only_once(self):
        rows = analyze(self.entries)
        index = next(i for i, row in enumerate(rows) if row['gaps'] >= 2 and not row['window_ms'])
        self.assertEqual(rows[index]['window_cap_us'], 1000)
        self.assertTrue(all(r['window_cap_us'] <= r['overlap_us'] <= r['selection_us']
                            for r in rows))
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / 'result.csv'
            table(self.archive, output)
            self.assertEqual(output.read_bytes(), self.archive.with_name('camera-window.csv').read_bytes())

    def test_identification_and_coverage(self):
        original = analyze(self.entries)
        for entry in self.entries:
            entry['reports'].reverse()
        self.assertEqual(analyze(self.entries), original)
        entry = self.entries[0]
        sub = entry['reports'][0]['subscription']
        sub['socket_bytes'] *= 2
        with self.assertRaisesRegex(ValueError, 'byte count'):
            analyze(self.entries)

    def test_reject_crossed_captures(self):
        swapped = deepcopy(self.entries)
        single, pair = swapped[0], swapped[-1]
        single['windows'], pair['windows'] = pair['windows'], single['windows']
        with self.assertRaisesRegex(ValueError, 'phone or subscription'):
            analyze(swapped)

    def test_pair_and_baseline_totals(self):
        rows = analyze(self.entries)
        paired = [r for r in rows if r['viewers'] == 2]
        self.assertEqual((len(rows), len(paired)), (16, 12))
        self.assertEqual(sum(r['frames'] for r in rows), 2148)
        self.assertEqual(sum(r['gaps'] for r in paired), 11)
        self.assertEqual(sum(r['overlap_us'] for r in paired), 3826034)
        self.assertEqual(sum(r['window_cap_us'] for r in paired), 7000)
        self.assertEqual(sum(r['window_ms'] for r in paired), 7)
        for r in paired[-2:]:
            self.assertEqual(r['gaps'], 0)
            for field in ['sequence', 'socket_bytes', 'recording_writes_us']:
                self.assertIsNone(r[field])
