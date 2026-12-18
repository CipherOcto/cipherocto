//! Addressed-send confinement tests (RFC-0876 Rule G5.19, RFC-0982 Rule D7c).
//!
//! An addressed send MUST reach exactly one peer: the one whose node id the
//! envelope names. The TCP adapter binds a peer's node id to its endpoint
//! from deployment configuration and writes only to that endpoint.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use octo_adapter_tcp::TcpAdapter;
use octo_network::dot::adapters::PlatformAdapter;
use octo_network::dot::domain::PlatformType;
use octo_network::dot::envelope::DeterministicEnvelope;
use octo_network::dot::error::PlatformAdapterError;
use octo_network::dot::BroadcastDomainId;
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::sync::Mutex;

/// Accept connections for `window` and record the non-empty byte bodies of
/// every connection. The adapter's `connect` opens a reader connection that
/// carries no bytes; a `send_message_to_peer` write is the non-empty body.
async fn collect_frames(listener: TcpListener, window: Duration) -> Vec<Vec<u8>> {
    let seen: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
    let deadline = tokio::time::Instant::now() + window;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        match tokio::time::timeout(remaining, listener.accept()).await {
            Ok(Ok((mut stream, _))) => {
                let seen = Arc::clone(&seen);
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let _ = tokio::time::timeout(
                        Duration::from_millis(300),
                        stream.read_to_end(&mut buf),
                    )
                    .await;
                    if !buf.is_empty() {
                        seen.lock().await.push(buf);
                    }
                });
            }
            _ => break,
        }
    }
    let out = seen.lock().await.clone();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn addressed_send_reaches_only_the_named_peer() {
    let listener_a = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr_a: SocketAddr = listener_a.local_addr().unwrap();
    let listener_b = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr_b: SocketAddr = listener_b.local_addr().unwrap();

    let frames_a = tokio::spawn(collect_frames(listener_a, Duration::from_millis(700)));
    let frames_b = tokio::spawn(collect_frames(listener_b, Duration::from_millis(700)));

    let adapter = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let peer_a = [0xAAu8; 32];
    let peer_b = [0xBBu8; 32];
    adapter.connect_peer(peer_a, addr_a).await.unwrap();
    adapter.connect_peer(peer_b, addr_b).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    let envelope = DeterministicEnvelope::default();
    let payload = b"addressed payload";
    let domain = BroadcastDomainId::new(PlatformType::Tcp, "test");

    let receipt = adapter
        .send_message_to_peer(peer_a, &domain, &envelope, payload)
        .await
        .expect("send to a bound peer succeeds");
    assert!(!receipt.platform_message_id.is_empty());

    let a = frames_a.await.unwrap();
    let b = frames_b.await.unwrap();
    assert_eq!(
        a.len(),
        1,
        "the named peer must receive exactly one frame, got {a:?}"
    );
    assert!(
        a[0].windows(payload.len()).any(|w| w == payload),
        "the frame must carry the payload"
    );
    assert!(
        b.is_empty(),
        "no other peer may receive the addressed frame, got {b:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn addressed_send_to_an_unbound_peer_refuses_without_fanout() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let frames = tokio::spawn(collect_frames(listener, Duration::from_millis(300)));

    let adapter = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    // A bound peer exists, so a fan-out would reach it. The named peer is
    // not bound.
    adapter.connect_peer([0xAAu8; 32], addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    let err = adapter
        .send_message_to_peer(
            [0xCCu8; 32],
            &BroadcastDomainId::new(PlatformType::Tcp, "test"),
            &DeterministicEnvelope::default(),
            b"must not reach anyone",
        )
        .await
        .expect_err("an unbound peer must be refused");
    assert!(
        matches!(err, PlatformAdapterError::Unimplemented { .. }),
        "expected Unimplemented, got {err:?}"
    );

    let received = frames.await.unwrap();
    assert!(
        received.is_empty(),
        "the unbound addressed send must not reach any peer, got {received:?}"
    );
}
