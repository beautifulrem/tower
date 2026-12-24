//! Ports for servers that a goal of a test starts itself.

use std::net::{TcpListener, TcpStream};
use std::time::Duration;

/// A free port from the range these tests use (17000–17100), so parallel suites on this machine do not collide, and
/// below the ports the system gives to whoever asks for any. Each test has a `slot` of its own, 20 ports wide.
pub(crate) fn free_port(slot: u16) -> u16 {
    (17000 + slot * 20..17000 + (slot + 1) * 20)
        .find(|p| TcpListener::bind(("127.0.0.1", *p)).is_ok() && !listening(*p))
        .unwrap_or_else(|| TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port())
}

pub(crate) fn listening(port: u16) -> bool {
    TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)).is_ok()
}
