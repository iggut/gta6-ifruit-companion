import gzip
import json
from pathlib import Path
import tempfile
import unittest

from build_pengvin_control import MOD, ROOT, prepare
from control_response import write
from pengvin_control import analyze, stalls, REQUEST, PRESS, MODE, WATCH, TICK
from pengvin_pressure import some

DOCS = ROOT / 'docs'


class PengvinControlTest(unittest.TestCase):
    def test_private_probe(self):
        with tempfile.TemporaryDirectory() as folder:
            dest = Path(folder) / 'probe'
            prepare(dest)
            for name in ['Cargo.toml', 'Cargo.lock', 'build.rs']:
                self.assertEqual((dest / name).read_bytes(), (MOD / name).read_bytes())
            self.assertIn('bench::start()', (dest / 'src/lib.rs').read_text())
            self.assertIn('bench::point(10,', (dest / 'src/server.rs').read_text())
            self.assertFalse((MOD / 'src/bench.rs').exists())
            with self.assertRaises(FileExistsError):
                prepare(dest)

    def test_counters_and_coverage(self):
        with tempfile.TemporaryDirectory() as folder:
            sample = Path(folder) / 'memory.pressure'
            sample.write_text('some avg10=0.40 total=1002\nfull avg10=0.01 total=30\n')
            self.assertEqual(some(sample), 1002)
            sample.write_text('full total=30\n')
            with self.assertRaises(ValueError):
                some(sample)
        p = [[1, 3, 300, 300], [3000, 3003, 800, 300]]
        self.assertEqual(stalls(p, 10, 2600),
                         dict(covered_ms=3.002, memory_ms=0.5, io_ms=0))
        for start, stop in [(2, 2600), (10, 3001), (3005, 3100)]:
            self.assertIsNone(stalls(p, start, stop)['memory_ms'])

    def test_reproduce_tables(self):
        for tag in ['original', 'reuse', 'disabled', '65-off', '65-on']:
            with self.subTest(tag=tag), tempfile.TemporaryDirectory() as folder:
                with gzip.open(DOCS / f'pengvin-exit-{tag}.json.gz') as source:
                    rows = analyze(json.load(source), include_status=tag.startswith('65-'))
                self.assertEqual(len(rows), 20)
                table = Path(folder) / 'table.csv'
                write(table, rows)
                self.assertEqual(table.read_bytes(), (DOCS / f'pengvin-exit-{tag}.csv').read_bytes())

    def test_status_uses_the_original_handset_clock(self):
        with gzip.open(DOCS / 'pengvin-exit-original.json.gz') as source:
            data = json.load(source)
        extended = analyze(data, include_status=True)
        for row, original in zip(extended, analyze(data), strict=True):
            self.assertEqual({k: row[k] for k in original}, original)
            self.assertAlmostEqual(row['status_to_local_ms'] + row['status_ms'], row['local_ms'])
            self.assertEqual(row['status_to_draw_ms'] + row['status_ms'], row['draw_ms'])
            self.assertAlmostEqual(row['mode_to_status_ms'] + row['status_to_local_ms'],
                                   row['mode_to_publish_ms'] + row['subscriber_ms'])
        self.assertTrue(any(row['status_to_local_ms'] < 0 for row in extended))

    def test_reject_invalid_traces(self):
        with gzip.open(DOCS / 'pengvin-exit-original.json.gz') as source:
            data = json.load(source)
        exit_tap = data['blocks'][0]['taps'][1]
        old, new = exit_tap['before'], exit_tap['after']
        for kind, route, index, value in [
                (PRESS, old, 3, 0), (REQUEST, old, 4, 1), (REQUEST, old, 0, -1),
                (PRESS, old, 2, new), (MODE, new, 3, 1), (WATCH, new, 1, TICK)]:
            with self.subTest(kind=kind, index=index):
                points = data['points'].copy()
                for i, event in enumerate(points):
                    if event[1:3] == [kind, route]:
                        points[i] = event.copy()
                        points[i][index] = value
                with self.assertRaises(ValueError):
                    analyze(dict(data, points=points))
        duplicate = next(p for p in data['points'] if p[1:3] == [PRESS, old])
        with self.assertRaises(ValueError):
            analyze(dict(data, points=data['points'] + [duplicate]))
        with self.assertRaises(ValueError):
            analyze(dict(data, pressure=[[0, 1, 60, 3], [2, 3, 50, 4]]))

    def test_missing_ticks_and_invalid_dispatch(self):
        with gzip.open(DOCS / 'pengvin-exit-original.json.gz') as source:
            data = json.load(source)
        points = data['points']
        with self.assertRaises(ValueError):
            analyze(dict(data, points=[p for p in points if p[1] != TICK]))
        old = data['blocks'][0]['taps'][1]['before']
        press = next(p for p in points if p[1:3] == [PRESS, old])
        press[0] = data['blocks'][0]['arrivals'][1][1] + 1
        with self.assertRaises(ValueError):
            analyze(data)
