//! `events.list` / `events.show` / `events.replay` / `events.tail`
//!
//! Phase 3: the in-memory `EventsBuffer` is the source of truth for
//! `list`/`show`/`replay`. `tail` returns the same shape plus the event
//! router's `lagged` total (`null` when no router is wired).
//!
//! Read endpoints (list/show/replay) never block; they take the
//! buffer's `parking_lot::Mutex` only for the duration of a single
//! snapshot, never across `.await`.

use serde_json::Value;

use super::super::protocol::{RpcError, RpcErrorCode};
use super::super::server::RpcHandler;
use crate::daemon::DaemonHandle;

const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 10_000;

#[derive(Debug)]
pub struct EventsList;

#[async_trait::async_trait]
impl RpcHandler for EventsList {
    fn name(&self) -> &'static str {
        "events.list"
    }
    async fn call(&self, h: DaemonHandle, params: Value) -> Result<Value, RpcError> {
        let limit = parse_limit(&params)?;
        let events = h.events_buffer().list_recent(limit);
        Ok(serde_json::json!({
            "events": events,
            "limit": limit,
            "buffer_len": h.events_buffer().len(),
            "total_evicted": h.events_buffer().total_evicted(),
        }))
    }
}

#[derive(Debug)]
pub struct EventsShow;

#[async_trait::async_trait]
impl RpcHandler for EventsShow {
    fn name(&self) -> &'static str {
        "events.show"
    }
    async fn call(&self, h: DaemonHandle, params: Value) -> Result<Value, RpcError> {
        let id = parse_id(&params)?;
        match h.events_buffer().get(id) {
            Some(ev) => Ok(serde_json::json!({
                "id": id,
                "event": ev,
            })),
            None => Err(RpcError {
                code: RpcErrorCode::InvalidParams.as_i32(),
                message: format!("unknown event id {id}"),
                data: Some(serde_json::json!({ "id": id })),
            }),
        }
    }
}

#[derive(Debug)]
pub struct EventsReplay;

#[async_trait::async_trait]
impl RpcHandler for EventsReplay {
    fn name(&self) -> &'static str {
        "events.replay"
    }
    async fn call(&self, h: DaemonHandle, params: Value) -> Result<Value, RpcError> {
        let since_id = params.get("since_id").and_then(|v| v.as_u64()).unwrap_or(0);
        let limit = parse_limit(&params)?;
        let events = h.events_buffer().list(Some(since_id), limit);
        Ok(serde_json::json!({
            "events": events,
            "since_id": since_id,
            "limit": limit,
            "buffer_len": h.events_buffer().len(),
        }))
    }
}

#[derive(Debug)]
pub struct EventsTail;

#[async_trait::async_trait]
impl RpcHandler for EventsTail {
    fn name(&self) -> &'static str {
        "events.tail"
    }
    async fn call(&self, h: DaemonHandle, params: Value) -> Result<Value, RpcError> {
        // Phase 3 Part A: `tail` returns the most-recent buffer snapshot
        // (same data as `list`). It is a non-blocking probe, not a stream.
        //
        // `lagged` is the event router's own dropped-event total. This
        // field used to be a hardcoded `0`, which told a consumer that
        // nothing had been dropped on a daemon with no router to ask.
        // `null` means no router is wired — not that zero events lagged.
        let limit = parse_limit(&params)?;
        let events = h.events_buffer().list_recent(limit);
        let lagged: Option<u64> = h.events_router().map(|r| r.total_lagged());
        Ok(serde_json::json!({
            "events": events,
            "lagged": lagged,
            "limit": limit,
            "buffer_len": h.events_buffer().len(),
        }))
    }
}

/// `events.list_kinds` — returns the canonical set of
/// `(kind, variant)` pairs that the daemon can produce. Derived
/// from the `InboundEvent` enum at compile time so a new typed
/// variant lands in the list automatically.
#[derive(Debug)]
pub struct EventsListKinds;

#[async_trait::async_trait]
impl RpcHandler for EventsListKinds {
    fn name(&self) -> &'static str {
        "events.list_kinds"
    }
    async fn call(&self, _h: DaemonHandle, _params: Value) -> Result<Value, RpcError> {
        let kinds = crate::events::known_kinds();
        Ok(serde_json::json!({
            "kinds": kinds,
            "count": kinds.len(),
        }))
    }
}

/// `events.unknown_stats` — returns the per-variant aggregate of
/// `InboundEvent::Unknown` emissions (sorted by count desc). Source:
/// the persister's in-memory map (mirrored to
/// `<events.ndjson>.unknown_stats.ndjson` on every emission).
///
/// With persistence disabled there is no map to read, so `stats` and
/// `count` are `null`. An empty array would assert that no unknown
/// variant was ever seen, which is a claim this daemon cannot make.
#[derive(Debug)]
pub struct EventsUnknownStats;

#[async_trait::async_trait]
impl RpcHandler for EventsUnknownStats {
    fn name(&self) -> &'static str {
        "events.unknown_stats"
    }
    async fn call(&self, h: DaemonHandle, _params: Value) -> Result<Value, RpcError> {
        let Some(persister) = h.events_persister_handle() else {
            return Ok(serde_json::json!({
                "stats": Value::Null,
                "count": Value::Null,
            }));
        };
        let stats = persister.unknown_stats_snapshot();
        Ok(serde_json::json!({
            "stats": stats,
            "count": stats.len(),
        }))
    }
}

/// `events.unknown_stats.history` — daily-rotated history of
/// per-variant aggregate counts. Returns up to `days` buckets
/// (default 30, max 90). Each bucket is a `{ day, stats: [...] }`
/// shape sourced from the daily snapshot file.
#[derive(Debug)]
pub struct EventsUnknownStatsHistory;

#[async_trait::async_trait]
impl RpcHandler for EventsUnknownStatsHistory {
    fn name(&self) -> &'static str {
        "events.unknown_stats.history"
    }
    async fn call(&self, h: DaemonHandle, params: Value) -> Result<Value, RpcError> {
        let days = params
            .get("days")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .unwrap_or(30)
            .clamp(1, 90);
        if h.events_persister_handle().is_none() {
            // Persistence disabled: there are no snapshot files to read.
            // `null` rather than an empty bucket list, which would claim
            // that no unknown variant was ever recorded.
            return Ok(serde_json::json!({
                "buckets": Value::Null,
                "count": Value::Null,
                "days_requested": days,
            }));
        }
        // The persister exposes the canonical events.ndjson path through its
        // UnknownStats sidecar — `unknown_stats_path` derives it from the
        // events.ndjson path. The handle keeps the events path private, so
        // the RPC reads via the process-global data dir layout.
        let data_dir = h.data_dir();
        let events_ndjson = crate::events_persister::default_persistence_path(&data_dir);
        let history = crate::events_persister::load_unknown_stats_history(&events_ndjson, days)
            .await
            .map_err(|e| RpcError {
                code: RpcErrorCode::Internal.as_i32(),
                message: format!("load history: {e}"),
                data: None,
            })?;
        let buckets: Vec<Value> = history
            .into_iter()
            .map(|b| {
                serde_json::json!({
                    "day": b.day,
                    "stats": b.stats.values().cloned().collect::<Vec<_>>(),
                })
            })
            .collect();
        Ok(serde_json::json!({
            "buckets": buckets,
            "count": buckets.len(),
            "days_requested": days,
        }))
    }
}

fn parse_limit(params: &Value) -> Result<usize, RpcError> {
    let n = params
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_LIMIT as u64);
    if n == 0 || n > MAX_LIMIT as u64 {
        return Err(RpcError {
            code: RpcErrorCode::InvalidParams.as_i32(),
            message: format!("limit must be 1..={MAX_LIMIT} (got {n})"),
            data: Some(serde_json::json!({ "limit": n })),
        });
    }
    Ok(n as usize)
}

fn parse_id(params: &Value) -> Result<u64, RpcError> {
    let id = params
        .get("id")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| RpcError {
            code: RpcErrorCode::InvalidParams.as_i32(),
            message: "missing or non-integer `id`".to_string(),
            data: None,
        })?;
    if id == 0 {
        return Err(RpcError {
            code: RpcErrorCode::InvalidParams.as_i32(),
            message: "id must be >= 1".to_string(),
            data: None,
        });
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::Daemon;
    use crate::events::{EventEnvelope, InboundEvent};
    use serde_json::json;

    fn handle() -> DaemonHandle {
        let tmp = tempfile::tempdir().expect("tempdir");
        Daemon::new_for_tests(tmp.path()).1
    }

    /// Handle with `events.persistence_enabled = false`, so the persister
    /// branches in the handlers take their unwired arm.
    fn handle_without_persistence() -> DaemonHandle {
        let tmp = tempfile::tempdir().expect("tempdir");
        Daemon::new_for_tests_without_persistence(tmp.path()).1
    }

    #[tokio::test]
    async fn events_list_returns_empty_when_no_events() {
        let h = handle();
        let v = EventsList.call(h, Value::Null).await.unwrap();
        assert!(v["events"].as_array().unwrap().is_empty());
        assert_eq!(v["buffer_len"], 0);
    }

    #[tokio::test]
    async fn events_list_returns_buffered_events() {
        let h = handle();
        h.events_buffer().push(InboundEvent::parse(EventEnvelope {
            raw: "Message(id: \"X\", peer: \"P\", sender: \"S\", text: \"hi\", kind: Text, is_group: false)".to_string(),
            ts_unix_ms: 1000,
            ts_mono_ns: 1,
        }));
        let v = EventsList.call(h.clone(), Value::Null).await.unwrap();
        assert_eq!(v["events"].as_array().unwrap().len(), 1);
        assert_eq!(v["buffer_len"], 1);
    }

    #[tokio::test]
    async fn events_list_respects_limit() {
        let h = handle();
        for i in 0..5 {
            h.events_buffer()
                .push(InboundEvent::synthetic_unknown("test", format!("m{i}")));
        }
        let v = EventsList
            .call(h.clone(), json!({ "limit": 3 }))
            .await
            .unwrap();
        assert_eq!(v["events"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn events_list_rejects_zero_limit() {
        let h = handle();
        let e = EventsList.call(h, json!({ "limit": 0 })).await.unwrap_err();
        assert_eq!(e.code, RpcErrorCode::InvalidParams.as_i32());
    }

    #[tokio::test]
    async fn events_list_rejects_oversize_limit() {
        let h = handle();
        let e = EventsList
            .call(h, json!({ "limit": 100_000 }))
            .await
            .unwrap_err();
        assert_eq!(e.code, RpcErrorCode::InvalidParams.as_i32());
    }

    #[tokio::test]
    async fn events_show_returns_event_by_id() {
        let h = handle();
        let id = h
            .events_buffer()
            .push(InboundEvent::synthetic_unknown("test", "m1"));
        let v = EventsShow
            .call(h.clone(), json!({ "id": id }))
            .await
            .unwrap();
        assert_eq!(v["id"], id);
        assert!(v["event"].is_object());
    }

    #[tokio::test]
    async fn events_show_unknown_id_returns_minus_32602() {
        let h = handle();
        let e = EventsShow.call(h, json!({ "id": 9999 })).await.unwrap_err();
        assert_eq!(e.code, RpcErrorCode::InvalidParams.as_i32());
    }

    #[tokio::test]
    async fn events_show_missing_id_returns_minus_32602() {
        let h = handle();
        let e = EventsShow.call(h, Value::Null).await.unwrap_err();
        assert_eq!(e.code, RpcErrorCode::InvalidParams.as_i32());
    }

    #[tokio::test]
    async fn events_replay_since_id_zero_returns_all() {
        let h = handle();
        for i in 0..3 {
            h.events_buffer()
                .push(InboundEvent::synthetic_unknown("test", format!("m{i}")));
        }
        let v = EventsReplay
            .call(h.clone(), json!({ "since_id": 0, "limit": 10 }))
            .await
            .unwrap();
        assert_eq!(v["events"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn events_tail_reports_lagged_as_null_when_no_router_is_wired() {
        // The test handle wires no event router, so there is no counter to
        // read. `0` would be a claim that nothing lagged; `null` says the
        // daemon does not know.
        let h = handle();
        h.events_buffer()
            .push(InboundEvent::synthetic_unknown("test", "t1"));
        let v = EventsTail.call(h.clone(), Value::Null).await.unwrap();
        assert!(
            v["lagged"].is_null(),
            "an unwired router must not report zero, got {}",
            v["lagged"]
        );
        assert_eq!(v["events"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn events_list_kinds_returns_all_typed_plus_unknown() {
        let h = handle();
        let v = EventsListKinds.call(h, Value::Null).await.unwrap();
        let kinds = v["kinds"].as_array().unwrap();
        // 54 typed + 1 unknown = 55 (per events.rs known_kinds()).
        assert_eq!(kinds.len(), 55, "got {kinds:?}");
        assert_eq!(v["count"], 55);
        // Spot-check a handful of canonical names.
        let set: std::collections::BTreeSet<&str> =
            kinds.iter().map(|s| s.as_str().unwrap()).collect();
        for k in [
            "message",
            "presence",
            "receipt",
            "group_update",
            "picture_update",
            "connected",
            "unknown",
        ] {
            assert!(set.contains(k), "missing kind {k}");
        }
    }

    #[tokio::test]
    async fn events_unknown_stats_is_empty_when_the_persister_measured_nothing() {
        // Persistence is on, so the aggregate is a real measurement: no
        // unknown variant has been emitted, and an empty array says exactly
        // that.
        let h = handle();
        let v = EventsUnknownStats.call(h, Value::Null).await.unwrap();
        assert_eq!(v["count"], 0);
        assert!(v["stats"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn events_unknown_stats_is_null_when_persistence_is_disabled() {
        // With no persister there is no aggregate to read. An empty array
        // would assert that no unknown variant was ever emitted, which is
        // a claim this daemon cannot make.
        let h = handle_without_persistence();
        let v = EventsUnknownStats.call(h, Value::Null).await.unwrap();
        assert!(
            v["stats"].is_null(),
            "an unwired persister must not report an empty aggregate, got {}",
            v["stats"]
        );
        assert!(v["count"].is_null(), "count must be null with stats");
    }

    #[tokio::test]
    async fn events_unknown_stats_history_is_null_when_persistence_is_disabled() {
        let h = handle_without_persistence();
        let v = EventsUnknownStatsHistory
            .call(h, json!({ "days": 7 }))
            .await
            .unwrap();
        assert!(
            v["buckets"].is_null(),
            "no persister means no snapshot files to report, got {}",
            v["buckets"]
        );
        assert!(v["count"].is_null(), "count must be null with buckets");
        assert_eq!(v["days_requested"], 7);
    }
}
