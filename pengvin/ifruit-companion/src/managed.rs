// SPDX-License-Identifier: GPL-3.0-or-later
//! Both ports own the relay through a private stdin pipe. Closing the pipe
//! (including on game crashes) stops the helper without touching other relays.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[cfg(unix)]
const IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ifruit-relay"));
#[cfg(windows)]
const IMAGE: &[u8] = include_bytes!("ifruit-relay.exe");

pub struct Managed {
    stop: Sender<()>,
    task: Option<JoinHandle<()>>,
}

impl Drop for Managed {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}

fn supervise(
    stop: Receiver<()>,
    config: &Path,
    run: impl Fn(&Path, &Receiver<()>) -> io::Result<()>,
    report: impl Fn(&str),
) {
    // A fixed path reclaims the previous image even after an abrupt game exit.
    let name = if cfg!(windows) {
        "ifruit-relay-managed.exe"
    } else {
        "ifruit-relay-managed"
    };
    let path = config.with_file_name(name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o700);
    }
    // Never follow an existing symlink or execute a stale helper after an update.
    let _ = fs::remove_file(&path);
    let result = options.open(&path).and_then(|mut f| f.write_all(IMAGE));
    if let Err(error) = result {
        report(&format!("cannot stage native relay: {error}"));
        return;
    }
    let mut delay = 1;
    while let Err(error) = run(&path, &stop) {
        report(&format!(
            "native relay stopped: {error}. Retrying in {delay}s"
        ));
        if stop.recv_timeout(Duration::from_secs(delay)) != Err(RecvTimeoutError::Timeout) {
            break;
        }
        delay = (delay * 2).min(30);
    }
    let _ = fs::remove_file(path);
}

fn start(
    config: &Path,
    run: impl Fn(&Path, &Receiver<()>) -> io::Result<()> + Send + 'static,
    report: impl Fn(&str) + Send + 'static,
) -> Option<Managed> {
    if std::env::var("IFRUIT_AUTO_RELAY").as_deref() == Ok("0") {
        return None;
    }
    let (stop, rx) = mpsc::channel();
    let path = config.to_owned();
    let task = thread::Builder::new()
        .name("ifruit-relay".into())
        .spawn(move || supervise(rx, &path, run, report))
        .ok()?;
    Some(Managed {
        stop,
        task: Some(task),
    })
}

#[cfg(unix)]
pub fn pengvin(host: pengvin_mod::Host, config: &Path) -> Option<Managed> {
    use std::os::{fd::AsFd, unix::net::UnixStream};
    let socket =
        Path::new(&std::env::var_os("XDG_RUNTIME_DIR")?).join("ifruit-companion/pengvin.sock");
    let cfg = config.to_str()?.to_owned();
    start(
        config,
        move |path, stop| {
            let (mut owner, child) = UnixStream::pair()?;
            owner.set_write_timeout(Some(Duration::from_secs(1)))?;
            let argv = [
                path.to_str().ok_or(io::ErrorKind::InvalidInput)?,
                "--managed",
                "--config",
                &cfg,
                "--socket",
                socket.to_str().ok_or(io::ErrorKind::InvalidInput)?,
            ];
            // Use the SDK helper outside the title's network namespace.
            let _process = host.programs().start(&argv, Some(child.as_fd()), 0, true)?;
            drop(child);
            while stop.recv_timeout(Duration::from_secs(2)) == Err(RecvTimeoutError::Timeout) {
                owner.write_all(b".")?;
            }
            Ok(())
        },
        move |msg| host.log(pengvin_mod::LogLevel::Warn, msg),
    )
}

#[cfg(windows)]
pub fn vodka(config: &Path, port: u16) -> Option<Managed> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let cfg = config.to_owned();
    start(
        config,
        move |path, stop| {
            let mut child = Command::new(path)
                .args(["--managed", "--config"])
                .arg(&cfg)
                .arg("--vodka-port")
                .arg(port.to_string())
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .stdin(Stdio::piped())
                .spawn()?;
            while stop.recv_timeout(Duration::from_secs(2)) == Err(RecvTimeoutError::Timeout) {
                if let Some(status) = child.try_wait()? {
                    return Err(io::Error::other(status.to_string()));
                }
            }
            drop(child.stdin.take());
            let _ = child.kill();
            child.wait()?;
            Ok(())
        },
        |msg| tracing::warn!("iFruit: {msg}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn restarts_on_failure_and_removes_only_its_own_image() {
        let dir = std::env::temp_dir().join(format!("ifruit-supervisor-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let cfg = dir.join("companion.json");
        fs::write(&cfg, "fixture").unwrap();
        let calls = Cell::new(0);
        let (_tx, stop) = mpsc::channel();
        supervise(
            stop,
            &cfg,
            |path, _| {
                assert_eq!(fs::read(path).unwrap(), IMAGE);
                calls.set(calls.get() + 1);
                if calls.get() == 1 {
                    Err(io::ErrorKind::BrokenPipe.into())
                } else {
                    Ok(())
                }
            },
            |_| {},
        );
        assert_eq!(calls.get(), 2);
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "fixture");
        fs::remove_file(cfg).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
