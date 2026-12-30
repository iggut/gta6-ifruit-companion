"""Instrument a private crate copy or summarize interleaved menu callback replays."""
import argparse
import csv
from pathlib import Path
import shutil
from statistics import median

ROOT = Path(__file__).resolve().parents[2]
HEADER = ['run', 'iteration', 'delay_ms', 'early', 'total_us', 'after_callback_us']
DELAYS = (8, 24, 75)

# Reuse the real watcher checks, including the identity pinned by its predecessor.
READ = """
#[cfg(test)]
pub(crate) fn replay_read(
    latest: &Arc<LatestRgba>, display: Display, route: u32, pixels: &[u8], known: u64,
) {
    Target { route, display, latest: latest.clone(), screen: AtomicU64::new(known) }
        .frame(10, pixels);
}
"""


def prepare(source, dest):
    """Copy only build and test inputs. Never edit a live checkout."""
    if source.resolve() in dest.resolve().parents:
        raise ValueError('Choose a directory outside the source crate')
    dest.mkdir(mode=0o700)
    for name in ('Cargo.toml', 'Cargo.lock', 'build.rs'):
        shutil.copyfile(source / name, dest / name)
    for name in ('src', 'third_party', 'native', 'tests', 'sdk'):
        shutil.copytree(source / name, dest / name,
                        ignore=shutil.ignore_patterns('target', '__pycache__'))
    server = dest / 'src/server.rs'
    anchor = '    fn native_phone() -> Arc<Bridge> {'
    content = server.read_text()
    if content.count(anchor) != 1:
        raise ValueError('Expected one native_phone test helper')
    test = Path(__file__).with_name('menu_publish.rs.in').read_text()
    server.write_text(content.replace(anchor, test + '\n' + anchor))
    with (dest / 'src/mirror.rs').open('a') as mirror:
        mirror.write(READ)


def report(path):
    data = {}
    with path.open(newline='') as src:
        reader = csv.reader(src)
        if next(reader, None) != HEADER:
            raise ValueError('Wrong replay format')
        for run, iteration, delay, early, total, after in reader:
            key = int(run), int(iteration), int(delay)
            if (key in data or early not in ('true', 'false')
                    or not 0 < int(after) <= int(total)):
                raise ValueError('Duplicate or invalid sample')
            data[key] = early == 'true', int(total), int(after)
    if data.keys() != {(r, i, d) for r in range(1, 5) for i in range(16) for d in DELAYS}:
        raise ValueError('Expected four complete replay runs')
    for label, runs in [('original', (1, 4)), ('changed', (2, 3))]:
        for delay in DELAYS:
            samples = [data[r, i, delay] for r in runs for i in range(16)]
            yield (label, delay, sum(row[0] for row in samples), len(samples),
                   *(median(row[j] for row in samples) / 1000 for j in (1, 2)))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--prepare', type=Path, metavar='DEST')
    parser.add_argument('--source', type=Path, default=ROOT / 'pengvin/ifruit-companion')
    parser.add_argument('--csv', type=Path, default=ROOT / 'docs/sunshine-publish.csv')
    args = parser.parse_args()
    if args.prepare:
        prepare(args.source, args.prepare)
    else:
        print('build delay_ms early samples total_ms after_callback_ms')
        for row in report(args.csv):
            print(*row[:4], *(f'{value:.2f}' for value in row[4:]))
