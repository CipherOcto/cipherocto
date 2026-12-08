//! `status.get` — 4-signal readiness breakdown per design §Readiness.
//!
//! Spec compliance F17, F18, F19, F20 (R1 review): the previous
//! implementation returned hardcoded `false` for `connected`,
//! `session_valid`, `synced`, `ready`, and `bot_state: "Disconnected"`.
//! After R1 the handler reads from the daemon's actual atomic
//! readiness flags + events buffer; `bot_state` defaults to
//! `Disconnected` (the adapter's 7-variant `BotState` enumerates all
//! reachable values; the runtime maps this through a string label
//! that matches the design's verbatim naming).

use serde_json::Value;
use std::collections::BTreeMap;

use super::super::protocol::RpcError;
use super::super::server::RpcHandler;
use crate::daemon::{DaemonHandle, DaemonPhase};
#[cfg(feature = "query")]
use crate::query::ReplayState;
use octo_time::wall::WallClock;

#[derive(Debug)]
pub struct StatusGet;

#[async_trait::async_trait]
impl RpcHandler for StatusGet {
    fn name(&self) -> &'static str {
        "status.get"
    }

    async fn call(&self, handle: DaemonHandle, _params: Value) -> Result<Value, RpcError> {
        let phase = match handle.phase() {
            DaemonPhase::Booting => "booting",
            DaemonPhase::Connected => "connected",
            DaemonPhase::SessionLost => "session_lost",
            DaemonPhase::ShuttingDown => "shutting_down",
        };
        // Spec compliance F17, F20: derive `connected`, `session_valid`,
        // `synced`, `ready` from the actual atomic flags set by the
        // connection watcher + SIGHUP reload path. `synced` is
        // driven by the sync-watcher task spawned in `bind_adapter`,
        // which flips the flag when the WA adapter fires its
        // `synced_notify` (i.e. `Event::OfflineSyncCompleted` or a
        // terminal 0-conversation `Event::HistorySync`). Rebind
        // clears it; non-WA adapters keep it `false` (the trait
        // default returns `None`).
        let connected = handle
            .is_ready_flag()
            .load(std::sync::atomic::Ordering::Relaxed);
        // Spec compliance F17: `session_valid` reflects whether the
        // server has authenticated our credentials. Two sources agree
        // it is valid: (a) the wacore BotState watcher has set the
        // ready atomic, or (b) the daemon phase has transitioned to
        // `Connected` (the watcher may not have published the atomic
        // yet — there is a brief race between phase promotion and the
        // atomic write). Mirror the same OR-fallback that `health.rs`
        // uses so the two RPCs agree.
        let session_valid = connected || phase == "connected";
        let synced = handle
            .is_synced_flag()
            .load(std::sync::atomic::Ordering::Relaxed);
        let ready = connected && session_valid;
        // Spec compliance F19: include all fields from the design's
        // status table. Every metric below is either **measured** or
        // `null` — never a constant standing in for a measurement.
        //
        // `last_event_ts_unix_ms` is the wall-clock instant of the most
        // recent event in the buffer, read from the event itself. It was
        // previously `events.largest_id()` — a monotonic sequence id
        // assigned on push, starting at 1 — published under a field name
        // that asserts unix milliseconds, so an operator read "42" as an
        // instant in 1970. The sequence id is still reported, under a
        // name that says what it is: `last_event_id`.
        let events = handle.events_buffer();
        let last_event_id = events.largest_id(); // 0 if buffer empty
        let last_event_ts_unix_ms = events.latest_event_ts_unix_ms(); // None if empty
        let uptime_secs = (now_unix_ms() - handle.started_at_unix_ms()).max(0) / 1000;
        let bot_state = handle.bot_state();
        // Inbound drops are the adapter's own counter. `null` means no
        // adapter is bound, or the adapter does not count drops — it does
        // NOT mean zero. This field was a hardcoded `0`, which reported
        // "nothing was dropped" for a daemon that had no idea.
        let dropped_inbound: Option<u64> =
            handle.adapter().and_then(|a| a.dropped_inbound_messages());
        // Persister backlog, read from the actor's upstream channel.
        // `null` when persistence is disabled — again, not zero.
        let stoolap_persist_queue_depth: Option<u64> = handle
            .events_persister_handle()
            .map(|p| p.queue_depth() as u64);
        // `bot_state_hint` carries the operator-facing message when
        // the daemon has detected a state the operator must act on.
        // Populated for `AwaitingUserAction` (phone-side second-
        // verification) and `AwaitingPasskey` (SHORTCAKE_PASSKEY
        // server-driven WebAuthn assertion request); other states
        // leave it as `null`.
        let bot_state_hint: Option<&'static str> = match bot_state {
            crate::daemon::BotStateMirror::AwaitingUserAction => {
                Some(crate::daemon::AWAITING_USER_ACTION_HINT)
            }
            crate::daemon::BotStateMirror::AwaitingPasskey => {
                Some(crate::daemon::AWAITING_PASSKEY_HINT)
            }
            _ => None,
        };
        let sink_lagged_total: BTreeMap<String, u64> = handle
            .events_router()
            .map(|r| {
                r.sink_lagged_snapshot()
                    .into_iter()
                    .collect::<BTreeMap<String, u64>>()
            })
            .unwrap_or_default();
        // Query replay state (cold-start NDJSON hydrate progress).
        // Operators tail this to know when `daemon.search` /
        // `messages.context` will return hydrated results. `null`
        // when the `query` feature is off or no subsystem installed.
        let query_replay: Value = {
            #[cfg(feature = "query")]
            {
                let subsystem = handle.query_subsystem();
                encode_query_replay(subsystem.as_deref())
            }
            #[cfg(not(feature = "query"))]
            {
                Value::Null
            }
        };
        Ok(serde_json::json!({
            "phase": phase,
            "connected": connected,
            "session_valid": session_valid,
            "synced": synced,
            "ready": ready,
            "bot_state": bot_state_label(bot_state),
            "bot_state_hint": bot_state_hint,
            "dropped_inbound": dropped_inbound,
            "last_event_ts_unix_ms": last_event_ts_unix_ms,
            "last_event_id": last_event_id,
            "uptime_secs": uptime_secs,
            "daemon_version": env!("CARGO_PKG_VERSION"),
            "api_version": daemon_api_version(),
            "rules_generations_resident": handle.rules().generations_resident(),
            "sink_lagged_total": sink_lagged_total,
            "stoolap_persist_queue_depth": stoolap_persist_queue_depth,
            "query_replay": query_replay,
        }))
    }
}

/// Encode the optional replay state into the `status.get` JSON
/// shape. Returns `Value::Null` when the subsystem is absent so
/// CLI/MCP clients can rely on `query_replay === null` as the
/// "query feature off" sentinel.
#[cfg(feature = "query")]
fn encode_query_replay(subsystem: Option<&crate::query::QuerySubsystem>) -> Value {
    let Some(s) = subsystem else {
        return Value::Null;
    };
    let state = s.replay_status();
    let mut obj = serde_json::Map::new();
    obj.insert("state".into(), Value::String(state.label().into()));
    match state {
        ReplayState::NotStarted => {}
        ReplayState::InProgress { lines_read } => {
            obj.insert("lines_read".into(), Value::Number(lines_read.into()));
        }
        ReplayState::Completed {
            lines_read,
            lines_handled,
            lines_failed_parse,
            took_ms,
        } => {
            obj.insert("lines_read".into(), Value::Number(lines_read.into()));
            obj.insert("lines_handled".into(), Value::Number(lines_handled.into()));
            obj.insert(
                "lines_failed_parse".into(),
                Value::Number(lines_failed_parse.into()),
            );
            obj.insert("took_ms".into(), Value::Number(took_ms.into()));
        }
        ReplayState::Failed { lines_read, error } => {
            obj.insert("lines_read".into(), Value::Number(lines_read.into()));
            obj.insert("error".into(), Value::String(error));
        }
        ReplayState::Cancelled { lines_read } => {
            obj.insert("lines_read".into(), Value::Number(lines_read.into()));
        }
    }
    Value::Object(obj)
}

fn bot_state_label(bs: crate::daemon::BotStateMirror) -> &'static str {
    use crate::daemon::BotStateMirror::*;
    match bs {
        Disconnected => "Disconnected",
        PairingQr => "PairingQr",
        PairingCode => "PairingCode",
        Connected => "Connected",
        Replaced => "Replaced",
        LoggedOut => "LoggedOut",
        SessionExpired => "SessionExpired",
        AwaitingUserAction => "AwaitingUserAction",
        AwaitingPasskey => "AwaitingPasskey",
    }
}

fn now_unix_ms() -> i64 {
    // Delegates to the canonical wall clock rather than reading `SystemTime`
    // here. Other crates still read the OS clock directly; this one no longer
    // adds a wall-clock helper of its own.
    octo_time::wall::SystemClock.unix_millis() as i64
}

fn daemon_api_version() -> &'static str {
    // Match the version marker declared in `Daemon::version` (kept
    // as a single source of truth).
    "1.0.0+phase5"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::Daemon;

    #[tokio::test]
    async fn status_get_phase_format() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let h = Daemon::new_for_tests(tmp.path()).1;
        let v = StatusGet.call(h, Value::Null).await.unwrap();
        assert_eq!(v["phase"], "booting");
        // Before any connection: connected/session_valid/ready/synced
        // are false; bot_state defaults to Disconnected.
        assert_eq!(v["connected"], false);
        assert_eq!(v["ready"], false);
        assert_eq!(v["bot_state"], "Disconnected");
        assert!(v["daemon_version"].is_string());
        assert_eq!(v["api_version"], "1.0.0+phase5");
        assert!(v["uptime_secs"].is_i64());
    }

    /// An empty buffer must report **no** last-event instant, not an
    /// instant of 0 (which reads as 1970) and not a sequence id.
    #[tokio::test]
    async fn status_get_reports_no_event_time_when_buffer_is_empty() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let h = Daemon::new_for_tests(tmp.path()).1;
        let v = StatusGet.call(h, Value::Null).await.unwrap();
        assert!(
            v["last_event_ts_unix_ms"].is_null(),
            "empty buffer must report null, not a fabricated instant: {}",
            v["last_event_ts_unix_ms"]
        );
        assert_eq!(v["last_event_id"], 0);
    }

    /// `last_event_ts_unix_ms` must be the event's own wall-clock
    /// timestamp. Regression: it used to publish `largest_id()` — a
    /// monotonic sequence id — under a field name asserting unix ms.
    #[tokio::test]
    async fn status_get_reports_event_timestamp_not_sequence_id() {
        use crate::events::{InboundEvent, MessageKind};
        let tmp = tempfile::tempdir().expect("tempdir");
        let h = Daemon::new_for_tests(tmp.path()).1;
        const EVENT_TS_MS: i64 = 1_735_689_600_000;
        let id = h.events_buffer().push(InboundEvent::Message {
            id: "wamid.test".into(),
            peer: "123@s.whatsapp.net".into(),
            sender: "123@s.whatsapp.net".into(),
            ts_unix_ms: EVENT_TS_MS,
            ts_mono_ns: 0,
            kind: MessageKind::Text,
            text: "hi".into(),
            media_token: None,
            reply_to: None,
            mentions: Vec::new(),
            mentions_truncated: false,
            from_me: false,
            is_group: false,
            view_once: false,
            ephemeral_expires_at_seconds: None,
        });
        let v = StatusGet.call(h, Value::Null).await.unwrap();
        assert_eq!(v["last_event_ts_unix_ms"], EVENT_TS_MS);
        assert_eq!(v["last_event_id"], id);
        assert_ne!(
            v["last_event_ts_unix_ms"].as_i64(),
            Some(id as i64),
            "the timestamp field must never carry the sequence id"
        );
    }

    /// Unmeasured metrics are `null`, never `0`. A hardcoded `0` reports
    /// "nothing was dropped" / "the persister is idle" for a daemon that
    /// is not measuring either.
    #[tokio::test]
    async fn status_get_reports_null_for_unmeasured_metrics() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let h = Daemon::new_for_tests(tmp.path()).1;
        let v = StatusGet.call(h, Value::Null).await.unwrap();
        assert!(
            v["dropped_inbound"].is_null(),
            "no adapter bound => drops are not measured, not zero: {}",
            v["dropped_inbound"]
        );
        // The test daemon enables the events persister, so the queue
        // depth IS measured here: an idle actor legitimately reports 0.
        // What matters is that the value comes from the channel rather
        // than from a constant, which is what the previous `0u64` was.
        assert!(
            v["stoolap_persist_queue_depth"].is_u64(),
            "persistence enabled => a measured depth, not null: {}",
            v["stoolap_persist_queue_depth"]
        );
        assert_eq!(v["stoolap_persist_queue_depth"], 0);
    }
}
