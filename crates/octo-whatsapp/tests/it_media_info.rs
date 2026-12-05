//! Integration smoke for `media.info`.
//!
//! `media.info` has no backing metadata cache, so it refuses with
//! `Unimplemented` (-32060) rather than resolving every token to `null`,
//! which was indistinguishable from "this token has no metadata". The handler
//! is still registered: the response must NOT be `-32601`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

use octo_whatsapp::config::{
    EventsConfig, MediaBufferConfig, RulesConfig, SecurityConfig, WhatsAppRuntimeConfig,
};
use octo_whatsapp::daemon::Daemon;

mod common;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn media_info_returns_null_in_phase2() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = WhatsAppRuntimeConfig {
        name: "media-info".to_string(),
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
                "method": "media.info",
                "params": { "media_ref_token": "test" },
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
    // Registered, but refusing: no metadata cache exists.
    let err = resp
        .get("error")
        .unwrap_or_else(|| panic!("media.info must refuse, not return a result: {resp}"));
    assert_ne!(
        err["code"].as_i64().unwrap_or(0),
        -32601,
        "media.info must stay registered, got {err}"
    );
    assert_eq!(
        err["code"].as_i64().unwrap_or(0),
        -32060,
        "media.info must refuse with Unimplemented, got {err}"
    );
}
