//! Shared readiness helpers for the daemon integration tests.
//!
//! Every daemon test boots a real [`octo_whatsapp::daemon::Daemon`] and
//! then waits for its unix socket to appear. That wait used to be
//! hand-rolled per test file as a fixed budget of fifty 20ms polls —
//! one second, no deadline. `Daemon::run` writes a `daemon.started`
//! audit row and builds the IPC handler registry *before* it calls
//! `UnixSocketServer::bind`, so boot cost is real, and `cargo test`
//! runs these binaries in parallel on a shared CI runner. Under that
//! load the fixed budget expired while the daemon was still starting,
//! and the failure surfaced as `socket file was never created` or
//! `timed out dialing` — in a different test on each run.
//!
//! Waiting to a deadline instead keeps a genuinely hung daemon bounded
//! (the test still fails, just later and with a clearer message) while
//! no longer letting a busy runner masquerade as a broken daemon.

#![allow(dead_code)] // each integration test crate uses a subset

use std::path::Path;
use std::time::{Duration, Instant};

use tokio::net::UnixStream as TokioUnixStream;

/// Upper bound on how long a test waits for the daemon to bind.
pub const SOCKET_READY_TIMEOUT: Duration = Duration::from_secs(15);

/// How often the helpers re-check the socket.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Wait until `sock` exists, up to [`SOCKET_READY_TIMEOUT`].
///
/// Returns whether the socket appeared. Callers that cannot proceed
/// without the daemon should assert on the result so a boot failure
/// reports as a missing socket rather than as a downstream connect
/// panic.
pub async fn wait_for_socket(sock: &Path) -> bool {
    let deadline = Instant::now() + SOCKET_READY_TIMEOUT;
    loop {
        if sock.exists() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

/// Wait for `sock` and panic with the socket path if it never appears.
pub async fn expect_socket(sock: &Path) {
    assert!(
        wait_for_socket(sock).await,
        "socket file was never created: {sock:?}"
    );
}

/// Connect to `sock`, retrying until [`SOCKET_READY_TIMEOUT`].
///
/// The socket file is created by `bind`, but a first connect can still
/// lose the race with the listener coming up, so the connect is
/// retried rather than assumed to succeed on the first attempt.
pub async fn dial(sock: &Path) -> TokioUnixStream {
    let deadline = Instant::now() + SOCKET_READY_TIMEOUT;
    loop {
        if let Ok(stream) = TokioUnixStream::connect(sock).await {
            return stream;
        }
        if Instant::now() >= deadline {
            panic!("timed out dialing {sock:?}");
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}
