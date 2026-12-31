// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional phone-kit host. PengVIn may run inside its own network namespace,
//! so it uses a private filesystem socket. Vodka uses a loopback-only port.

#[cfg(windows)]
use std::net::{Ipv4Addr, UdpSocket as Socket};
#[cfg(unix)]
use std::os::unix::net::UnixDatagram as Socket;
use std::sync::LazyLock;

static LINK: LazyLock<Option<Link>> =
    LazyLock::new(|| Link::new(&std::env::var("IFRUIT_PHONE_KIT").ok()?));

struct Link {
    socket: Socket,
    tag: [u8; 64],
}

impl Link {
    fn new(spec: &str) -> Option<Self> {
        let (endpoint, tag) = spec.rsplit_once(':')?;
        if !tag.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let tag = tag.as_bytes().try_into().ok()?;
        #[cfg(windows)]
        let socket = {
            let port: u16 = endpoint.parse().ok()?;
            if port < 1024 {
                return None;
            }
            let socket = Socket::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
            socket.connect((Ipv4Addr::LOCALHOST, port)).ok()?;
            socket
        };
        #[cfg(unix)]
        let socket = {
            let path = std::path::Path::new(endpoint);
            if !path.is_absolute() || !path.exists() {
                return None;
            }
            let socket = Socket::bind(format!("{endpoint}.game")).ok()?;
            socket.connect(path).ok()?;
            socket
        };
        socket.set_nonblocking(true).ok()?;
        Some(Self { socket, tag })
    }

    fn send(&self, body: &[u8]) {
        if !(2..=2048).contains(&body.len()) {
            return;
        }
        let mut buf = [0; 64 + 2048];
        buf[..64].copy_from_slice(&self.tag);
        buf[64..64 + body.len()].copy_from_slice(body);
        let _ = self.socket.send(&buf[..64 + body.len()]);
    }

    fn read<'a>(&self, buf: &'a mut [u8]) -> Option<&'a [u8]> {
        let n = self.socket.recv(buf).ok()?;
        if !(66..=2112).contains(&n) || buf[..64] != self.tag {
            return None;
        }
        Some(&buf[64..n])
    }
}

pub(crate) fn send(data: &[u8]) {
    if let Some(link) = LINK.as_ref() {
        link.send(data);
    }
}

pub(crate) fn receive() -> Option<String> {
    let mut buf = [0; 2113];
    let data = LINK.as_ref()?.read(&mut buf)?;
    let msg = serde_json::from_slice::<serde_json::Value>(data).ok()?;
    // Never let a host message select a VISE topic. Only the dedicated
    // runtime consumes messages, on the game thread, under its own app id.
    match msg.get("t")?.as_str()? {
        "apps" | "frame" | "call" | "emit" | "exit" | "gone" => {
            std::str::from_utf8(data).ok().map(String::from)
        }
        _ => None,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn only_the_selected_local_renderer_can_supply_a_page() {
        let endpoint = std::env::temp_dir().join(format!("ifruit-kit-test-{}", std::process::id()));
        let host = Socket::bind(&endpoint).unwrap();
        host.set_read_timeout(Some(std::time::Duration::from_secs(1)))
            .unwrap();
        let label = "a".repeat(64);
        let link = Link::new(&format!("{}:{}", endpoint.display(), label)).unwrap();
        let mut bytes = [0; 2200];
        link.send(br#"{"t":"hello"}"#);
        let (n, addr) = host.recv_from(&mut bytes).unwrap();
        assert_eq!(&bytes[64..n], br#"{"t":"hello"}"#);
        host.send_to(
            format!("{}{{}}", "b".repeat(64)).as_bytes(),
            addr.as_pathname().unwrap(),
        )
        .unwrap();
        assert!(link.read(&mut bytes).is_none());
        host.send_to(
            format!("{}{{}}", label).as_bytes(),
            addr.as_pathname().unwrap(),
        )
        .unwrap();
        assert_eq!(link.read(&mut bytes), Some("{}".as_bytes()));
        std::fs::remove_file(&endpoint).unwrap();
        std::fs::remove_file(addr.as_pathname().unwrap()).unwrap();
        assert!(Link::new("9999:short").is_none());
        assert!(Link::new(&format!("192.168.1.30:1234:{label}")).is_none());
        assert!(Link::new(&format!("0:{label}")).is_none());
    }
}
