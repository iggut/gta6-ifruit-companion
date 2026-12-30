from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from menu_publish import ROOT, prepare, report


TRACE = ROOT / 'docs/sunshine-publish.csv'


class MenuPublish(unittest.TestCase):
    def test_recorded_comparison(self):
        rows = list(report(TRACE))
        self.assertEqual([(name, delay, early, total) for name, delay, early, total, *_ in rows],
                         [(name, delay, count, 32)
                          for name, count in [('original', 0), ('changed', 32)]
                          for delay in (8, 24, 75)])
        self.assertEqual([f'{ms:.2f}' for *_, ms, _ in rows],
                         ['23.73', '38.39', '91.74', '11.18', '11.68', '11.20'])

    def test_missing_duplicate_or_invalid_sample(self):
        rows = TRACE.read_text().splitlines(keepends=True)
        with TemporaryDirectory() as d:
            target = Path(d) / 'replay.csv'
            for bad in [rows[:-1], rows + rows[1:2],
                        [rows[0], rows[1].replace('false', 'maybe'), *rows[2:]]]:
                target.write_text(''.join(bad))
                with self.assertRaises(ValueError):
                    list(report(target))

    def test_only_private_copy_is_instrumented(self):
        source = ROOT / 'pengvin/ifruit-companion'
        with TemporaryDirectory() as d:
            target = Path(d) / 'probe'
            prepare(source, target)
            for name, marker in [('server.rs', 'fn menu_publish_replay()'),
                                 ('mirror.rs', 'fn replay_read(')]:
                self.assertNotIn(marker, (source / 'src' / name).read_text())
                self.assertEqual((target / 'src' / name).read_text().count(marker), 1)
            with self.assertRaises(FileExistsError):
                prepare(source, target)
