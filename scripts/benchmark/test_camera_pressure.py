import csv
import gzip
import tempfile
import unittest
from pathlib import Path

from camera_pressure import analyze, frames_for_route, load_samples
from pengvin_pressure import CAMERA_FIELDS, camera_sample


class PressureTest(unittest.TestCase):
    def test_scope_and_system_are_separate(self):
        with tempfile.TemporaryDirectory() as tmp:
            group = Path(tmp)
            for name, value in [('memory.pressure', 2), ('io.pressure', 5), ('system', 91)]:
                (group / name).write_text(f'some avg10=0.00 total=100\nfull total={value}\n')
            (group / 'memory.events.local').write_text('low 8\nhigh 3\nmax 4\noom 5\noom_kill 1\n')
            for field, value in [('current', 512), ('swap.current', 256), ('max', 'max')]:
                (group / ('memory.' + field)).write_text(str(value) + '\n')
            row = dict(zip(('mem', 'io', *CAMERA_FIELDS), camera_sample(group, group / 'system'), strict=True))
            self.assertEqual(row, dict(mem=100, io=100, full=2, iof=5, sys_full=91,
                                       resident=512, swap=256, limit='max', high=3,
                                       max=4, oom=5, killed=1))
            self.assertIsNone(load_samples([dict(row, start=0, end=1)])[0]['limit'])
            (group / 'memory.events.local').unlink()
            with self.assertRaises(FileNotFoundError):
                camera_sample(group, group / 'system')

    def setUp(self):
        self.samples = [
            dict(start=i*20000, end=i*20000+100, resident=500+i, swap=0,
                 limit='800', full=i*100, iof=i*50, sys_full=i*500,
                 high=i//10, max=0, oom=0, killed=0)
            for i in range(32)]
        self.frames = [
            dict(arrival_us=t, route=5, published_us=stamp, timed=1)
            for t, stamp in [(10000, 1000), (50000, 1000), (260000, 251000), (530000, 501001)]]

    def run_analysis(self):
        return analyze(load_samples(self.samples), frames_for_route(self.frames, 5, 10000, 530000))

    def test_threshold_and_duplicates(self):
        r = self.run_analysis()
        self.assertEqual(r['publications'], 3)
        self.assertEqual(r['longest_ms'], 250.001)
        self.assertEqual(r['over_250_ms']['intervals'], 1)
        self.assertEqual(r['other']['intervals'], 1)
        self.assertEqual(r['title_memory_full_ms'], 2.7)
        self.assertEqual(r['system_memory_full_ms'], 13.5)
        self.assertEqual(r['peak_sampled_bytes'], 527)
        self.assertEqual(r['limit_events']['high'], 2)
        self.frames.pop()
        self.assertIsNone(self.run_analysis()['over_250_ms']['median_title_memory_full_pct'])

    def test_pressure_inside_arrivals_excludes_shared_boundary_samples(self):
        # The first interval ends at 260000, at the start of a read at
        # 260000..260100. Neither interval can count the preceding increase.
        for i, sample in enumerate(self.samples):
            sample['full'] = min(5, max(0, i - 1)) * 20_000
            if i >= 13:
                sample['full'] += 12_000
            sample['full'] += min(100_001, max(0, i - 13) * 20_000)
        r = self.run_analysis()
        self.assertEqual(r['title_memory_full_ms'], 212.001)
        first, second = r['other'], r['over_250_ms']
        self.assertEqual(first['interior_memory_full_ms'], 100)
        self.assertEqual(first['interior_over_100_ms'], 0)
        self.assertEqual(second['interior_memory_full_ms'], 100.001)
        self.assertEqual(second['interior_over_100_ms'], 1)
        self.assertEqual(second['interior_intervals'], 1)

    def test_short_arrivals_have_no_interior_estimate(self):
        samples = load_samples(self.samples)
        frames = [(10000, 1), (18000, 300001), (39000, 300002)]
        result = analyze(samples, frames)
        for name in ('over_250_ms', 'other'):
            self.assertEqual(result[name]['intervals'], 1)
            self.assertEqual(result[name]['interior_intervals'], 0)
            self.assertIsNone(result[name]['interior_memory_full_ms'])
            self.assertEqual(result[name]['interior_over_100_ms'], 0)

    def test_redmagic_without_renderer_helper(self):
        docs = Path(__file__).resolve().parents[2] / 'docs'
        with gzip.open(docs / 'pengvin-pressure-73.csv.gz', 'rt') as stream:
            samples = load_samples(csv.DictReader(stream))
        with gzip.open(docs / 'pengvin-frames-73.csv.gz', 'rt') as stream:
            frames = frames_for_route(csv.DictReader(stream), 33, 15_000_000, 225_000_000)
        result = analyze(samples, frames)
        self.assertEqual(result['publications'], 3764)
        self.assertEqual(result['title_memory_full_ms'], 40460.216)
        gaps = result['over_250_ms']
        self.assertEqual(gaps['intervals'], 108)
        self.assertEqual(gaps['interior_intervals'], 108)
        self.assertEqual(gaps['interior_over_100_ms'], 108)
        self.assertEqual(gaps['interior_memory_full_ms'], 35412.608)
        self.assertEqual(result['other']['interior_intervals'], 2899)
        self.assertEqual(result['other']['interior_over_100_ms'], 15)

    def test_reject_lost_coverage(self):
        for bad in [self.samples[1:], self.samples[:-6], self.samples[:5]+self.samples[10:]]:
            with self.assertRaises(ValueError):
                analyze(load_samples(bad), [(10000, 1), (530000, 2)])
        for field, value in [('limit', 'max'), ('full', 0), ('iof', -1), ('start', 0)]:
            original = self.samples[5].copy()
            self.samples[5][field] = value
            with self.assertRaises(ValueError):
                self.run_analysis()
            self.samples[5] = original
        with self.assertRaisesRegex(ValueError, '--camera'):
            load_samples([dict(start=0, end=1, mem=0, io=0)])

    def test_route_change_or_reset(self):
        for field, value in [('timed', 0), ('published_us', 100), ('route', 7), ('arrival_us', 40000)]:
            row = self.frames[2].copy()
            self.frames[2][field] = value
            with self.assertRaises(ValueError):
                self.run_analysis()
            self.frames[2] = row
