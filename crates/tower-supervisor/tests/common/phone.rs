//! Turning the phone page on.

use std::net::TcpListener;

use tower_core::view::Settings;
use tower_supervisor::Supervisor;

/// Turns the page on, on the local network too, and returns its port. A port that was free can be taken before the page
/// binds it (tests run side by side), so a page that lost its port that way gets another.
pub(crate) fn page_on(sup: &Supervisor) -> u16 {
    loop {
        let remote_port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        sup.save_settings(Settings { remote_enabled: true, remote_port, remote_local_network: true, ..sup.settings() })
            .unwrap();
        match sup.remote_info().problem {
            None => return remote_port,
            Some(problem) => assert!(problem.contains("Address already in use"), "{problem}"),
        }
    }
}
