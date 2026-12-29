"""Check the two local consumers separately from Android measurements."""
import gzip
import json
from pathlib import Path
import tempfile
import unittest

from control_response import write
from pengvin_host import analyze, capture

DOCS = Path(__file__).resolve().parents[2] / 'docs'


def sample():
    # All clocks are Linux monotonic microseconds. The first status can be
    # delivered before or after its matching frame, depending on scheduling.
    return dict(commands=[
        dict(action='open', before=2, after=3, start=0, status=10, jpeg=20, timed=True),
        dict(action='exit', before=3, after=4, start=5000, status=201000, jpeg=320000, timed=False)],
        frames=[[3, 22, 1, 123], [4, 321000, 0, 0]],
        points=[[t, k, route, detail, 0] for t, k, route, detail in [
            (5, 6, 3, 1), (42, 3, 3, 0), (5020, 1, 3, 0), (5040, 2, 3, 130),
            (6000, 3, 3, 0), (6010, 4, 3, 1), (136020, 5, 3, 1),
            (200000, 6, 4, 0), (200001, 7, 4, 33), (310000, 8, 4, 0),
            (315000, 9, 4, 0), (318000, 10, 4, 0), (320000, 3, 4, 0)]])


class HostTraceTest(unittest.TestCase):
    def test_reproduce_tables(self):
        for mode in ('off', 'on'):
            prefix = DOCS / f'pengvin-exit-65-{mode}-host'
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as folder:
                with gzip.open(prefix.with_suffix('.json.gz')) as source:
                    rows = analyze(json.load(source))
                self.assertEqual(len(rows), 10)
                table = Path(folder) / 'table.csv'
                write(table, rows)
                self.assertEqual(table.read_bytes(), prefix.with_suffix('.csv').read_bytes())

    def test_capture_omits_other_sessions_and_rejects_probe_loss(self):
        data = sample()
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'pg').mkdir()
            (root / 'a.jsonl').write_text(''.join(
                json.dumps(dict(row, unrelated='omitted')) + '\n' for row in data['commands']))
            (root / 'pg/frames.csv').write_text(
                'route,arrival_us,timed,published_us\n3,22,1,123\n3,71,1,150\n'
                '4,321000,0,0\n5,3000000,1,789\n')
            (root / 'pressure.csv').write_text('start,end,mem,io\n3000000,3000001,100,5\n')
            points = root / 'points.csv'
            points.write_text(''.join(','.join(map(str, row)) + '\n' for row in data['points']))
            self.assertEqual(capture(root, ['a']), dict(data, pressure=[]))
            with points.open('a') as stream:
                stream.write('3000000,3,5,0,1\n')
            with self.assertRaisesRegex(ValueError, 'lost events'):
                capture(root, ['a'])

    def test_distinct_consumers(self):
        row, = analyze(sample())
        self.assertEqual(row['status_to_frame_ms'], 119)
        self.assertEqual(row['status_to_observer_ms'], 120)
        self.assertEqual(row['mode_to_publish_ms'], 118)
        self.assertEqual(row['publish_to_frame_ms'], 2)
        self.assertEqual(row['publish_to_observer_ms'], 3)
        self.assertEqual(row['pauses'], 0)
        self.assertNotIn('draw_ms', row)
        data = sample()
        data['commands'][1]['status'] = 322000
        self.assertEqual(analyze(data)[0]['status_to_frame_ms'], -2)

    def test_reject_broken_trace(self):
        for key, value in [('jpeg', 317999), ('status', 10), ('start', 5021),
                           ('after', 7), ('timed', True)]:
            data = sample()
            data['commands'][1][key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                analyze(data)
        data = sample()
        data['points'][0][-1] = 1
        with self.assertRaises(ValueError):
            analyze(data)
