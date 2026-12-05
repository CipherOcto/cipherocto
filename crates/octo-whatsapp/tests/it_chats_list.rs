//! Integration smoke for `chats.list`.
//!
//! There is no chat index, so the handler refuses with `-32060 Unimplemented`
//! rather than returning an empty array a caller could not tell from an
//! account with no chats. The test asserts the method is wired (i.e. NOT
//! `-32601 Method not found`) and that the wire response is a JSON-RPC
//! envelope.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

use octo_whatsapp::config::{
    EventsConfig, MediaBufferConfig, RulesConfig, SecurityConfig, WhatsAppRuntimeConfig,
};
use octo_whatsapp::daemon::Daemon;

mod common;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chats_list_is_registered_in_registry() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = WhatsAppRuntimeConfig {
        name: "chats-list".to_string(),
        data_dir: tmp.path().join("data"),
        log_dir: tmp.path().join("log"),
        socket_dir: tmp.path().to_path_buf(),
        media_buffer: MediaBufferConfig::default(),
        events: EventsConfig::default(),
        // Explicit opt-out: `bearer_required` now defaults to true, so a test
        // that needs to reach the handler must disable it deliberately rather
        // than inheriting an insecure default. Matches the idiom already used
        // by `it_daemon_chain.rs`.
        security: SecurityConfig {
            bearer_required: false,
            hermetic_bypass: true,
            ..SecurityConfig::default()
        },
        observability: Default::default(),
        rules: RulesConfig::default(),
        ..Default::default()
    };
    cfg.validate().unwrap();
    std::fs::create_dir_all(cfg.data_dir.clone()).unwrap();
    std::fs::create_dir_all(cfg.log_dir.clone()).unwrap();

    let daemon = Daemon::new(cfg.clone());
    let cancel = daemon.cancel_token();
    let daemon_task = tokio::spawn(async move { daemon.run().await });

    let sock = cfg.socket_path();
    common::expect_socket(&sock).await;

    let resp_json = tokio::task::spawn_blocking({
        let sock = sock.clone();
        move || {
            let mut s = UnixStream::connect(&sock).unwrap();
            let req = serde_json::json!({
                "id": 1,
                "method": "chats.list",
                "params": { "kind": "dm", "limit": 50 },
            });
            let mut line = serde_json::to_string(&req).unwrap();
            line.push('\n');
            s.write_all(line.as_bytes()).unwrap();
            let mut reader = BufReader::new(s);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            line
        }
    })
    .await
    .unwrap();

    cancel.cancel();
    let _ = daemon_task.await;

    let resp: serde_json::Value = serde_json::from_str(resp_json.trim()).unwrap();
    assert_eq!(resp["id"], 1);
    // Handler is registered → NOT a -32601 "method not found" error.
    if let Some(err) = resp.get("error") {
        assert_ne!(
            err["code"].as_i64().unwrap_or(0),
            -32601,
            "chats.list should be registered, got {err}"
        );
    }
    // Either a successful result with a `chats` array, or a structured
    // refusal. Both are acceptable; the method must stay registered.
    if resp.get("result").is_some() {
        assert!(resp["result"]["chats"].is_array());
    }
}
