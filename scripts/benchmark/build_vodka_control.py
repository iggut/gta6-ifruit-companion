"""Prepare a disposable VISE timing build. Never package its plugin for players."""
import argparse
from pathlib import Path
import shutil

ROOT = Path(__file__).resolve().parents[2]

# Keep the hot path bounded. No file I/O on the input, encode or graphics thread.
PROBE = r"""
mod bench {
    use std::{io::Write, sync::{OnceLock, mpsc}, time::Instant};
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    type Event = (u64, u32, u32, u32);
    static SINK: OnceLock<(Instant, mpsc::SyncSender<Event>)> = OnceLock::new();
    static LOST: AtomicU32 = AtomicU32::new(0);
    pub(crate) fn start() -> std::io::Result<()> {
        let path = std::env::var_os("IFRUIT_BENCH_CSV")
            .ok_or_else(|| std::io::Error::other("Set IFRUIT_BENCH_CSV for the disposable probe"))?;
        let mut file = std::fs::File::create_new(path)?;
        let (tx, rx) = mpsc::sync_channel::<Event>(8192);
        std::thread::Builder::new().name("Control timings".into()).spawn(move || {
            for (us, kind, value, detail) in rx {
                if writeln!(file, "{us},{kind},{value},{detail},{}", LOST.load(Relaxed)).is_err() {
                    break;
                }
            }
        })?;
        SINK.set((Instant::now(), tx)).map_err(|_| std::io::Error::other("Duplicate timing sink"))?;
        Ok(())
    }
    #[unsafe(no_mangle)]
    pub(crate) extern "C" fn bench_point(kind: u32, value: u32, detail: u32) {
        if let Some((start, tx)) = SINK.get() {
            if tx.try_send((start.elapsed().as_micros() as u64, kind, value, detail)).is_err() {
                LOST.fetch_add(1, Relaxed);
            }
        }
    }
}
"""


def inject(path, anchor, extra, before=False):
    code = path.read_text()
    if code.count(anchor) != 1:
        raise ValueError(f"Expected a unique probe position in {path.name} for {anchor}")
    path.write_text(code.replace(anchor, extra+anchor if before else anchor+extra))


def prepare(dest):
    dest.mkdir(mode=0o700)
    shutil.copyfile(ROOT / "VERSION", dest / "VERSION")
    for folder in ("vodka/asi", "vodka/standalone", "pengvin/ifruit-companion/src",
                   "pengvin/ifruit-companion/native"):
        shutil.copytree(ROOT / folder, dest / folder,
                        ignore=shutil.ignore_patterns("target", "__pycache__"))
    asi = dest / "vodka/asi"
    shared = dest / "pengvin/ifruit-companion/src"
    runtime = dest / "vodka/standalone/runtime.rs"
    encoder = asi / "src/phone_companion.rs"
    with (asi / "src/lib.rs").open("a") as file:
        file.write(PROBE)
    inject(encoder, "pub fn start_encoder() -> std::io::Result<()> {", "\n    crate::bench::start()?;")
    inject(shared / "server.rs", "let id = socket.map_or(HTTP_TOUCH, |s| s.id);",
           "\n    if event.down == Some(1) { crate::bench::bench_point(1, event.route_id.unwrap_or(0), 0); }")
    inject(shared / "server.rs", "let vk = parse_camera_key_action(action, vk)",
           'if action == "exit" { crate::bench::bench_point(2, route_id.unwrap_or(0), 0); }\n    ', True)
    inject(shared / "phone_touch.rs", "pending.queue.push_back(Control::Button(",
           "crate::bench::bench_point(3, pending.route(), vk.into());\n            ", True)
    inject(runtime, "queue.tick(now, |code, down| {",
           "\n        crate::bench::bench_point(4, code.into(), down.into());")
    inject(runtime, "let hud_viewfinder = crate::mouselook::hud_component_visible(0x85f4_84de);",
           "\n    crate::bench::bench_point(5, hud_viewfinder.into(), capture::is_viewfinder_mode().into());")
    inject(shared / "server.rs", "self.retire_capture(&mut pending);",
           "\n            crate::bench::bench_point(6, pending.route(), camera.into());")
    gpu = asi / "gpu.cpp"
    inject(gpu, 'extern "C" void portrait_seen();',
           '\nextern "C" void bench_point(unsigned, unsigned, unsigned);')
    inject(gpu, "struct Slot {", "\n    unsigned ticket = 0;")
    inject(gpu, "s.stamp = now;", """
    static unsigned ticket = 0;
    s.ticket = ++ticket;
    bench_point(7, route, s.ticket);""")
    inject(gpu, "++s.serial;", "\n            bench_point(8, s.route, s.ticket);")
    inject(gpu, "best->busy = true;", "\n    bench_point(9, best->route, best->ticket);")
    inject(encoder, "let camera = frame == 3;", "\n                crate::bench::bench_point(10, route, 0);")
    inject(encoder, "previous_route = route;", "\n                    crate::bench::bench_point(11, route, 0);")
    inject(runtime, "if published {", "\n                crate::bench::bench_point(12, route, 0);")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dest", type=Path)
    prepare(parser.parse_args().dest)
