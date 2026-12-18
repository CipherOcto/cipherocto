//! Write-path: mirrors `InboundEvent` into the `events` + `messages`
//! tables. Uses `INSERT OR IGNORE` everywhere so replaying the NDJSON
//! canonical log at boot is safe — duplicates collapse on `events.id`
//! PK.
//!
//! `QueryIngester` is fed from the existing `events_persister`
//! broadcast bus (`PersisterIngress::tx_clone`), so the live sender
//! path adds no new `.await`. See
//! `docs/plans/2026-07-11-whatsapp-query-layer-design.md` Part 1.
//!
//! Gated behind the `query` cargo feature.

use std::result::Result as StdResult;
use thiserror::Error;

use crate::events::{InboundEvent, MessageKind};
use octo_storage_core::stoolap::Value;
use octo_storage_core::Database;

/// Errors the ingester can surface to the broadcast-loop driver.
#[derive(Debug, Error)]
pub enum QueryError {
    #[error("stoolap error: {0}")]
    Stoolap(#[from] octo_storage_core::stoolap::Error),
    #[error("serialize event: {0}")]
    Serialize(#[from] serde_json::Error),
}

pub type Result<T> = StdResult<T, QueryError>;

/// Owns a handle to the embedded SQL DB and exposes a single
/// synchronous `ingest` entry point. Cheap to share via `Arc`.
pub struct QueryIngester {
    db: Database,
}

impl std::fmt::Debug for QueryIngester {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QueryIngester").finish_non_exhaustive()
    }
}

impl QueryIngester {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Borrow the underlying database. Useful for `QueryService` /
    /// boot-time rebuilders that need direct read access.
    pub fn db(&self) -> &Database {
        &self.db
    }

    /// Mirror one `InboundEvent` into `events` (always) and `messages`
    /// (when the variant is `Message`). `id` is the same monotonic id
    /// the `EventsBuffer` assigned; using it as the PK makes replay
    /// safe via `INSERT OR IGNORE`.
    ///
    /// `recorded_at = (ts_unix_ms, ts_wall_ns)` is the wall-clock pair
    /// (milliseconds and nanoseconds) from the time the event was
    /// *observed* by the
    /// query subsystem — either the live broadcast loop (uses
    /// `now()`) or the NDJSON replay path (uses
    /// `PersistedEvent.ts_unix_ms/ts_wall_ns` set at first write).
    /// When the event-internal ts is zero (Receipt / Presence /
    /// Unknown variants — WA doesn't ship timestamps for those), we
    /// fall back to `recorded_at` so the SQL row carries a
    /// meaningful chronological value instead of 0. This keeps
    /// `ORDER BY ts_unix_ms DESC` and `since_ts_unix_ms` filters
    /// useful for operators.
    pub fn ingest(&self, id: u64, recorded_at: (i64, u64), ev: &InboundEvent) -> Result<()> {
        let (ev_ts_unix_ms, ev_ts_wall_ns) = event_ts(ev);
        let ts_unix_ms = if ev_ts_unix_ms > 0 {
            ev_ts_unix_ms
        } else {
            recorded_at.0
        };
        let ts_wall_ns = if ev_ts_wall_ns > 0 {
            ev_ts_wall_ns
        } else {
            // recorded_at.1 is u64; stoolap::Value::from doesn't
            // accept u64, so narrow to i64 — the value still fits
            // for any wall-clock timestamp in nanoseconds we'll ever
            // observe (Unix epoch ⇒ ~10^18 ns ⇒ well under 2^63).
            recorded_at.1 as i64
        };
        let kind = event_kind_tag(ev);
        let variant = event_variant(ev);
        let (peer, sender, chat_jid) = event_denorm(ev);
        let payload = serde_json::to_string(ev)?;

        self.insert_idempotent(
            "INSERT INTO events \
             (id, ts_unix_ms, ts_wall_ns, kind, variant, peer, sender, chat_jid, payload) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            vec![
                Value::from(id as i64),
                Value::from(ts_unix_ms),
                Value::from(ts_wall_ns),
                Value::from(kind),
                opt_text(variant),
                opt_text(peer),
                opt_text(sender),
                opt_text(chat_jid),
                Value::from(payload),
            ],
        )?;

        if let Some(msg) = message_row(ev) {
            self.insert_idempotent(
                "INSERT INTO messages \
                 (event_id, peer, sender, ts_unix_ms, kind, text, media_token, \
                  from_me, is_group, view_once, ephemeral_expires_at_seconds, consumed_at_unix_ms) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                vec![
                    Value::from(id as i64),
                    Value::from(msg.peer),
                    Value::from(msg.sender),
                    Value::from(ts_unix_ms),
                    Value::from(msg.kind_str),
                    Value::from(msg.text),
                    opt_text(msg.media_token),
                    bool_i64(msg.from_me),
                    bool_i64(msg.is_group),
                    bool_i64(msg.view_once),
                    msg.ephemeral_expires_at_seconds
                        .map(Value::from)
                        .unwrap_or(Value::null_unknown()),
                    Value::null_unknown(), // consumed_at_unix_ms: NULL on ingest; set by messages.read_view_once.
                ],
            )?;
        } else if let Some(un) = unavailable_row(ev) {
            self.insert_idempotent(
                "INSERT INTO unavailable_messages \
                 (id, ts_unix_ms, ts_wall_ns, kind, peer, sender, is_unavailable) \
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
                vec![
                    Value::from(id as i64),
                    Value::from(ts_unix_ms),
                    Value::from(ts_wall_ns),
                    Value::from(un.kind_str),
                    Value::from(un.peer),
                    Value::from(un.sender),
                    bool_i64(un.is_unavailable),
                ],
            )?;
        } else if let Some(dmc) = disappearing_mode_change_row(ev) {
            self.insert_idempotent(
                "INSERT INTO disappearing_mode_changes \
                 (id, ts_unix_ms, ts_wall_ns, jid, duration_seconds) \
                 VALUES (?, ?, ?, ?, ?)",
                vec![
                    Value::from(id as i64),
                    Value::from(ts_unix_ms),
                    Value::from(ts_wall_ns),
                    Value::from(dmc.jid),
                    Value::from(dmc.duration_seconds),
                ],
            )?;
        }
        Ok(())
    }

    /// Run an `INSERT` and swallow idempotency errors so the boot-time
    /// NDJSON replay collapses duplicates on the events.id PK without
    /// aborting the rest of the rebuild. Stoolap surfaces both
    /// `PrimaryKeyConstraint` (PK violation) and `UniqueConstraint`
    /// (secondary unique index) as distinct variants.
    fn insert_idempotent(&self, sql: &str, params: Vec<Value>) -> Result<()> {
        match self.db.execute(sql, params) {
            Ok(_) => Ok(()),
            Err(octo_storage_core::stoolap::Error::PrimaryKeyConstraint { .. })
            | Err(octo_storage_core::stoolap::Error::UniqueConstraint { .. }) => Ok(()),
            Err(e) => Err(QueryError::from(e)),
        }
    }

    /// Hermetic helper for tests: truncate the derived views without
    /// touching NDJSON. Production code must never call this.
    #[doc(hidden)]
    pub fn reset_for_tests(&self) -> Result<()> {
        self.db.execute("DELETE FROM events", ())?;
        self.db.execute("DELETE FROM messages", ())?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

struct MediaRow {
    peer: String,
    sender: String,
    kind_str: &'static str,
    text: String,
    media_token: Option<String>,
    from_me: bool,
    is_group: bool,
    view_once: bool,
    ephemeral_expires_at_seconds: Option<u32>,
}

struct UnavailableRow {
    kind_str: &'static str,
    peer: String,
    sender: String,
    is_unavailable: bool,
}

struct DisappearingModeChangeRow {
    jid: String,
    duration_seconds: u32,
}

fn message_row(ev: &InboundEvent) -> Option<MediaRow> {
    match ev {
        InboundEvent::Message {
            peer,
            sender,
            kind,
            text,
            media_token,
            from_me,
            is_group,
            view_once,
            ephemeral_expires_at_seconds,
            ..
        } => Some(MediaRow {
            peer: peer.clone(),
            sender: sender.clone(),
            kind_str: message_kind_str(*kind),
            text: text.clone(),
            media_token: media_token.clone(),
            from_me: *from_me,
            is_group: *is_group,
            view_once: *view_once,
            ephemeral_expires_at_seconds: *ephemeral_expires_at_seconds,
        }),
        _ => None,
    }
}

fn unavailable_row(ev: &InboundEvent) -> Option<UnavailableRow> {
    match ev {
        InboundEvent::Unavailable {
            unavailable_type,
            peer,
            sender,
            is_unavailable,
            ..
        } => Some(UnavailableRow {
            kind_str: unavailable_kind_str(*unavailable_type),
            peer: peer.clone(),
            sender: sender.clone(),
            is_unavailable: *is_unavailable,
        }),
        _ => None,
    }
}

fn disappearing_mode_change_row(ev: &InboundEvent) -> Option<DisappearingModeChangeRow> {
    match ev {
        InboundEvent::DisappearingModeChanged {
            jid,
            duration_seconds,
            ..
        } => Some(DisappearingModeChangeRow {
            jid: jid.clone(),
            duration_seconds: *duration_seconds,
        }),
        _ => None,
    }
}

fn event_ts(ev: &InboundEvent) -> (i64, i64) {
    let ts = ev.ts_unix_ms();
    let wall_ns = ev.ts_wall_ns().unwrap_or(0);
    (ts, wall_ns as i64)
}

fn event_kind_tag(ev: &InboundEvent) -> &'static str {
    ev.event_kind()
}

fn event_variant(ev: &InboundEvent) -> Option<String> {
    Some(match ev {
        InboundEvent::Message { kind, .. } => message_kind_str(*kind).to_string(),
        InboundEvent::Receipt { kind, .. } => receipt_kind_str(*kind).to_string(),
        InboundEvent::Presence { kind, .. } => presence_kind_str(*kind).to_string(),
        InboundEvent::Story { kind, .. } => story_kind_str(*kind).to_string(),
        InboundEvent::CommunityUpdate { kind, .. } => community_update_kind_str(*kind).to_string(),
        InboundEvent::NewsletterUpdate { kind, .. } => {
            newsletter_update_kind_str(*kind).to_string()
        }
        InboundEvent::Unavailable {
            unavailable_type, ..
        } => unavailable_kind_str(*unavailable_type).to_string(),
        InboundEvent::DisappearingModeChanged {
            duration_seconds, ..
        } => {
            format!("duration_{duration_seconds}")
        }
        InboundEvent::GroupUpdate { action_kind, .. } => action_kind.clone(),
        InboundEvent::IncomingCall { .. } => "offered".to_string(),
        InboundEvent::MissedCall { .. } => "missed".to_string(),
        InboundEvent::CallEndedElsewhere { .. } => "ended".to_string(),
        InboundEvent::ServerAck { ack_class, .. } => {
            ack_class.clone().unwrap_or_else(|| "unknown".to_string())
        }
        InboundEvent::PinUpdate { pinned, .. } => {
            if *pinned {
                "pinned".into()
            } else {
                "unpinned".into()
            }
        }
        InboundEvent::ArchiveUpdate { archived, .. } => {
            if *archived {
                "archived".into()
            } else {
                "unarchived".into()
            }
        }
        InboundEvent::StarUpdate { starred, .. } => {
            if *starred {
                "starred".into()
            } else {
                "unstarred".into()
            }
        }
        InboundEvent::MuteUpdate { muted, .. } => {
            if *muted {
                "muted".into()
            } else {
                "unmuted".into()
            }
        }
        InboundEvent::UserStatusMuteUpdate { muted, .. } => {
            if *muted {
                "muted".into()
            } else {
                "unmuted".into()
            }
        }
        InboundEvent::PictureUpdate {
            removed,
            picture_id,
            ..
        } => {
            if *removed {
                "removed".into()
            } else {
                picture_id.clone().unwrap_or_else(|| "set".into())
            }
        }
        InboundEvent::LoggedOut { cause, .. } => cause.clone().unwrap_or_else(|| "unknown".into()),
        InboundEvent::TemporaryBan { reason, .. } => reason.clone(),
        InboundEvent::ConnectFailure { reason, .. } => reason.clone(),
        InboundEvent::LabelEditUpdate { deleted, color, .. } => {
            if *deleted {
                "deleted".into()
            } else {
                format!("color_{}", color.unwrap_or(0))
            }
        }
        InboundEvent::LabelAssociationUpdate { labeled, .. } => {
            if *labeled {
                "labeled".into()
            } else {
                "unlabeled".into()
            }
        }
        InboundEvent::PairSuccess { device_id, .. } => format!("device_{device_id}"),
        InboundEvent::PairError { code, .. } => format!("code_{code}"),
        InboundEvent::PairingCodeRefresh {
            timeout_seconds, ..
        } => {
            format!("timeout_{timeout_seconds}")
        }
        InboundEvent::BusinessStatusUpdate { status_kind, .. } => status_kind.clone(),
        InboundEvent::MexNotification { payload_kind, .. } => payload_kind.clone(),
        InboundEvent::OfflineSyncPreview { total, .. } => format!("total_{total}"),
        InboundEvent::IdentityChange { timestamp_ms, .. } => format!("ts_{timestamp_ms}"),
        _ => return None,
    })
}

fn event_denorm(ev: &InboundEvent) -> (Option<String>, Option<String>, Option<String>) {
    match ev {
        InboundEvent::Message { peer, sender, .. } => {
            (Some(peer.clone()), Some(sender.clone()), Some(peer.clone()))
        }
        InboundEvent::Reaction { peer, from, .. } => {
            (Some(peer.clone()), Some(from.clone()), Some(peer.clone()))
        }
        InboundEvent::Receipt { peer, .. } | InboundEvent::Story { peer, .. } => {
            (Some(peer.clone()), None, Some(peer.clone()))
        }
        InboundEvent::GroupUpdate {
            group_jid,
            participant,
            ..
        } => (
            Some(group_jid.clone()),
            participant.clone(),
            Some(group_jid.clone()),
        ),
        InboundEvent::IncomingCall { peer, .. }
        | InboundEvent::MissedCall { peer, .. }
        | InboundEvent::CallEndedElsewhere { peer, .. } => {
            (Some(peer.clone()), None, Some(peer.clone()))
        }
        InboundEvent::CommunityUpdate { jid, .. }
        | InboundEvent::NewsletterUpdate { jid, .. }
        | InboundEvent::DisappearingModeChanged { jid, .. } => {
            (Some(jid.clone()), None, Some(jid.clone()))
        }
        InboundEvent::Unavailable { peer, sender, .. } => {
            (Some(peer.clone()), Some(sender.clone()), Some(peer.clone()))
        }
        InboundEvent::Presence { jid, .. } => {
            (Some(jid.clone()), Some(jid.clone()), Some(jid.clone()))
        }
        InboundEvent::PictureUpdate { jid, .. }
        | InboundEvent::UserAboutUpdate { jid, .. }
        | InboundEvent::PushNameUpdate { jid, .. }
        | InboundEvent::ContactUpdated { jid, .. }
        | InboundEvent::ContactNumberChanged { jid, .. }
        | InboundEvent::ContactUpdate { jid, .. }
        | InboundEvent::PinUpdate { jid, .. }
        | InboundEvent::MuteUpdate { jid, .. }
        | InboundEvent::ArchiveUpdate { jid, .. }
        | InboundEvent::StarUpdate { jid, .. }
        | InboundEvent::MarkChatAsReadUpdate { jid, .. }
        | InboundEvent::DeleteChatUpdate { jid, .. }
        | InboundEvent::ClearChatUpdate { jid, .. }
        | InboundEvent::UserStatusMuteUpdate { jid, .. }
        | InboundEvent::DeleteMessageForMeUpdate { jid, .. }
        | InboundEvent::BusinessStatusUpdate { jid, .. } => {
            (Some(jid.clone()), None, Some(jid.clone()))
        }
        InboundEvent::DeviceListUpdate { user, .. } => {
            (Some(user.clone()), None, Some(user.clone()))
        }
        InboundEvent::LabelAssociationUpdate { chat_jid, .. } => {
            (Some(chat_jid.clone()), None, Some(chat_jid.clone()))
        }
        InboundEvent::ServerAck { peer: Some(p), .. } => (Some(p.clone()), None, Some(p.clone())),
        InboundEvent::ServerAck { peer: None, .. } => (None, None, None),
        InboundEvent::IdentityChange { jid: Some(j), .. } => {
            (Some(j.clone()), None, Some(j.clone()))
        }
        InboundEvent::IdentityChange { jid: None, .. } => (None, None, None),
        _ => (None, None, None),
    }
}

fn opt_text(v: Option<String>) -> Value {
    match v {
        Some(s) => Value::from(s),
        None => Value::null_unknown(),
    }
}

fn bool_i64(b: bool) -> Value {
    Value::from(if b { 1i64 } else { 0i64 })
}

pub fn message_kind_str(kind: MessageKind) -> &'static str {
    match kind {
        MessageKind::Text => "text",
        MessageKind::Image => "image",
        MessageKind::Video => "video",
        MessageKind::Audio => "audio",
        MessageKind::Voice => "voice",
        MessageKind::Sticker => "sticker",
        MessageKind::Document => "document",
        MessageKind::Contact => "contact",
        MessageKind::Location => "location",
        MessageKind::Poll => "poll",
        MessageKind::Reaction => "reaction",
    }
}

pub fn receipt_kind_str(k: crate::events::ReceiptKind) -> &'static str {
    match k {
        crate::events::ReceiptKind::Read => "read",
        crate::events::ReceiptKind::Delivered => "delivered",
        crate::events::ReceiptKind::Played => "played",
    }
}

pub fn presence_kind_str(k: crate::events::PresenceKind) -> &'static str {
    match k {
        crate::events::PresenceKind::Available => "available",
        crate::events::PresenceKind::Unavailable => "unavailable",
        crate::events::PresenceKind::Typing => "typing",
        crate::events::PresenceKind::Recording => "recording",
    }
}

pub fn story_kind_str(k: crate::events::StoryKind) -> &'static str {
    match k {
        crate::events::StoryKind::Posted => "posted",
        crate::events::StoryKind::Viewed => "viewed",
    }
}

pub fn community_update_kind_str(k: crate::events::CommunityUpdateKind) -> &'static str {
    match k {
        crate::events::CommunityUpdateKind::Created => "created",
        crate::events::CommunityUpdateKind::Deactivated => "deactivated",
        crate::events::CommunityUpdateKind::Linked => "linked",
        crate::events::CommunityUpdateKind::Unlinked => "unlinked",
    }
}

pub fn newsletter_update_kind_str(k: crate::events::NewsletterUpdateKind) -> &'static str {
    match k {
        crate::events::NewsletterUpdateKind::Subscribed => "subscribed",
        crate::events::NewsletterUpdateKind::Unsubscribed => "unsubscribed",
        crate::events::NewsletterUpdateKind::MessageReceived => "message_received",
        crate::events::NewsletterUpdateKind::PictureChanged => "picture_changed",
        crate::events::NewsletterUpdateKind::NameChanged => "name_changed",
        crate::events::NewsletterUpdateKind::StateChanged => "state_changed",
    }
}

pub fn unavailable_kind_str(k: crate::events::UnavailableKind) -> &'static str {
    match k {
        crate::events::UnavailableKind::Unknown => "unknown",
        crate::events::UnavailableKind::ViewOnce => "view_once",
        crate::events::UnavailableKind::Hosted => "hosted",
        crate::events::UnavailableKind::Bot => "bot",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventEnvelope;
    use crate::query::schema::migrate;

    fn synth_message(id: u64, peer: &str, text: &str, ts: i64) -> InboundEvent {
        InboundEvent::Message {
            id: format!("M{id}"),
            peer: peer.to_string(),
            sender: peer.to_string(),
            ts_unix_ms: ts,
            ts_wall_ns: 0,
            kind: MessageKind::Text,
            text: text.to_string(),
            media_token: None,
            reply_to: None,
            mentions: Vec::new(),
            mentions_truncated: false,
            from_me: false,
            is_group: false,
            view_once: false,
            ephemeral_expires_at_seconds: None,
        }
    }

    fn row_count(db: &Database, table: &str) -> i64 {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        let mut rows = db.query(&sql, ()).expect("count query");
        let row = rows.next().expect("at least one row").expect("ok row");
        row.get::<i64>(0).expect("i64")
    }

    fn row_count_where(db: &Database, table: &str, where_clause: &str) -> i64 {
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE {where_clause}");
        let mut rows = db.query(&sql, ()).expect("count query");
        let row = rows.next().expect("at least one row").expect("ok row");
        row.get::<i64>(0).expect("i64")
    }

    #[test]
    fn message_round_trip_through_events_and_messages() {
        let db = Database::open_in_memory().expect("open");
        migrate(&db).expect("migrate");
        let ingester = QueryIngester::new(db);
        for i in 0..3 {
            ingester
                .ingest(
                    10 + i,
                    (1000 + i as i64, 0),
                    &synth_message(10 + i, "peer_a", "hello", 1000 + i as i64),
                )
                .expect("ingest message");
        }
        assert_eq!(row_count(ingester.db(), "events"), 3);
        assert_eq!(row_count(ingester.db(), "messages"), 3);
        // denormalized columns populated
        assert_eq!(
            row_count_where(ingester.db(), "messages", "peer = 'peer_a'"),
            3
        );
        assert_eq!(
            row_count_where(ingester.db(), "events", "kind = 'message'"),
            3
        );
    }

    #[test]
    fn receipt_inserts_only_events_row() {
        let db = Database::open_in_memory().expect("open");
        migrate(&db).expect("migrate");
        let ingester = QueryIngester::new(db);
        let ev = InboundEvent::parse(EventEnvelope {
            raw: r#"Receipt(msg_id: "M", peer: "p", type: Delivered)"#.into(),
            ts_unix_ms: 2000,
            ts_wall_ns: 0,
        });
        ingester.ingest(42, (2000, 0), &ev).expect("ingest receipt");
        assert_eq!(row_count(ingester.db(), "events"), 1);
        assert_eq!(row_count(ingester.db(), "messages"), 0);
        assert_eq!(
            row_count_where(ingester.db(), "events", "kind = 'receipt'"),
            1
        );
        assert_eq!(
            row_count_where(ingester.db(), "events", "variant = 'delivered'"),
            1
        );
    }

    #[test]
    fn replay_same_event_id_is_idempotent() {
        let db = Database::open_in_memory().expect("open");
        migrate(&db).expect("migrate");
        let ingester = QueryIngester::new(db);
        let ev = synth_message(99, "peer_c", "replay me", 5000);
        ingester.ingest(99, (5000, 0), &ev).expect("ingest 1");
        ingester
            .ingest(99, (5000, 0), &ev)
            .expect("ingest 2 (replay)");
        ingester
            .ingest(99, (5000, 0), &ev)
            .expect("ingest 3 (replay)");
        assert_eq!(row_count(ingester.db(), "events"), 1);
        assert_eq!(row_count(ingester.db(), "messages"), 1);
    }

    #[test]
    fn variant_subkinds_extract_correctly() {
        let db = Database::open_in_memory().expect("open");
        migrate(&db).expect("migrate");
        let ingester = QueryIngester::new(db);
        // Receipt(Delivered) — parser reads `type` field (CamelCase
        // values: Delivered/Read/Played/Sender).
        let ev1 = InboundEvent::parse(EventEnvelope {
            raw: r#"Receipt(msg_id: "M1", peer: "p", type: Delivered)"#.into(),
            ts_unix_ms: 1,
            ts_wall_ns: 0,
        });
        ingester.ingest(1, (1, 0), &ev1).unwrap();
        // Receipt(Read)
        let ev2 = InboundEvent::parse(EventEnvelope {
            raw: r#"Receipt(msg_id: "M2", peer: "p", type: Read)"#.into(),
            ts_unix_ms: 2,
            ts_wall_ns: 0,
        });
        ingester.ingest(2, (2, 0), &ev2).unwrap();
        // Receipt(Played) — third receipt variant for per-kind extraction
        let ev3 = InboundEvent::parse(EventEnvelope {
            raw: r#"Receipt(msg_id: "M3", peer: "p", type: Played)"#.into(),
            ts_unix_ms: 3,
            ts_wall_ns: 0,
        });
        ingester.ingest(3, (3, 0), &ev3).unwrap();
        assert_eq!(
            row_count_where(ingester.db(), "events", "variant = 'delivered'"),
            1
        );
        assert_eq!(
            row_count_where(ingester.db(), "events", "variant = 'read'"),
            1
        );
        assert_eq!(
            row_count_where(ingester.db(), "events", "variant = 'played'"),
            1
        );
    }

    /// Receipts / Presence / Unknown variants carry `ts_unix_ms = 0`
    /// because the WA websocket doesn't include one. The ingester
    /// must fall back to the caller-supplied `recorded_at` so the
    /// SQL mirror has a useful chronological value (this matters
    /// for `ORDER BY ts_unix_ms DESC` and `since_ts_unix_ms`
    /// filters). Before 2026-07-12 every receipt row landed with
    /// `ts_unix_ms = 0`, breaking both.
    #[test]
    fn recorded_at_fallback_when_event_ts_is_zero() {
        let db = Database::open_in_memory().expect("open");
        migrate(&db).expect("migrate");
        let ingester = QueryIngester::new(db);
        let ev = InboundEvent::parse(EventEnvelope {
            raw: r#"Receipt(msg_id: "M", peer: "p", type: Delivered)"#.into(),
            ts_unix_ms: 0, // receipt has no wall-clock; ingester falls back
            ts_wall_ns: 0,
        });
        let recorded_at: (i64, u64) = (1_783_887_512_357, 999);
        ingester
            .ingest(7, recorded_at, &ev)
            .expect("ingest zero-ts receipt");
        let mut rows = ingester
            .db()
            .query("SELECT ts_unix_ms, ts_wall_ns FROM events WHERE id = 7", ())
            .expect("q");
        let row = rows.next().expect("row").expect("ok");
        let ts: i64 = row.get::<i64>(0).unwrap();
        let wall_ns: i64 = row.get::<i64>(1).unwrap();
        assert_eq!(
            ts, recorded_at.0,
            "ingester falls back to recorded_at when event ts is 0"
        );
        assert_eq!(wall_ns, recorded_at.1 as i64);
    }

    /// When the event-internal ts is non-zero, the ingester must
    /// use it directly (don't overwrite with `recorded_at`). The
    /// recorded_at fallback is only for the zero case.
    #[test]
    fn event_internal_ts_takes_precedence_over_recorded_at() {
        let db = Database::open_in_memory().expect("open");
        migrate(&db).expect("migrate");
        let ingester = QueryIngester::new(db);
        let _ev = InboundEvent::parse(EventEnvelope {
            raw: "Receipt(msg_id: \"M\", peer: \"p\", type: Delivered)".into(),
            ts_unix_ms: 0, // parser sets to 0 anyway; we override below via Message
            ts_wall_ns: 0,
        });
        // Use a real Message variant so the event ts is non-zero.
        let ev = synth_message(8, "peer_x", "hi", 1234);
        let recorded_at: (i64, u64) = (9_999_999, 7);
        ingester.ingest(8, recorded_at, &ev).expect("ingest");
        let mut rows = ingester
            .db()
            .query("SELECT ts_unix_ms FROM events WHERE id = 8", ())
            .expect("q");
        let row = rows.next().expect("row").expect("ok");
        let ts: i64 = row.get::<i64>(0).unwrap();
        assert_eq!(
            ts, 1234,
            "event-internal ts (1234) is used, not recorded_at"
        );
    }

    /// Phase 7.K: a view-once Image message with `ephemeral_expires_at_seconds`
    /// populated must persist both flags to the `messages` table.
    #[test]
    fn ingest_view_once_message_persists_flags() {
        let db = Database::open_in_memory().expect("open");
        migrate(&db).expect("migrate");
        let ingester = QueryIngester::new(db);
        let raw = r#"Message(id: "M1", peer: "X", sender: "Y", text: "", kind: Image, media_token: "tok", view_once: true, ephemeral_expires_at_seconds: 86400, is_group: false)"#;
        let ev = InboundEvent::parse(EventEnvelope {
            raw: raw.into(),
            ts_unix_ms: 1000,
            ts_wall_ns: 0,
        });
        ingester.ingest(42, (1000, 0), &ev).expect("ingest");
        let mut rows = ingester
            .db()
            .query(
                "SELECT view_once, ephemeral_expires_at_seconds FROM messages WHERE event_id = 42",
                (),
            )
            .expect("q");
        let row = rows.next().expect("row").expect("ok");
        let view_once: i64 = row.get::<i64>(0).unwrap();
        let ephemeral: Option<i64> = row.get::<i64>(1).ok();
        assert_eq!(view_once, 1, "view_once flag persisted");
        assert_eq!(
            ephemeral,
            Some(86400),
            "ephemeral_expires_at_seconds persisted"
        );
    }

    /// Phase 7.K: an `InboundEvent::Unavailable` (companion view-once
    /// fanout) lands in `unavailable_messages`.
    #[test]
    fn ingest_unavailable_writes_to_dedicated_table() {
        let db = Database::open_in_memory().expect("open");
        migrate(&db).expect("migrate");
        let ingester = QueryIngester::new(db);
        let raw = r#"Unavailable(id: "M9", peer: "X", sender: "Y", kind: view_once, is_unavailable: true, ts: 1700000000)"#;
        let ev = InboundEvent::parse(EventEnvelope {
            raw: raw.into(),
            ts_unix_ms: 1700000000,
            ts_wall_ns: 0,
        });
        ingester.ingest(7, (1700000000, 0), &ev).expect("ingest");
        let mut rows = ingester
            .db()
            .query(
                "SELECT kind, peer FROM unavailable_messages WHERE id = 7",
                (),
            )
            .expect("q");
        let row = rows.next().expect("row").expect("ok");
        let kind: String = row.get::<String>(0).unwrap();
        let peer: String = row.get::<String>(1).unwrap();
        assert_eq!(kind, "view_once");
        assert_eq!(peer, "X");
    }

    /// Phase 7.K: `InboundEvent::DisappearingModeChanged` lands in the
    /// `disappearing_mode_changes` table.
    #[test]
    fn ingest_disappearing_mode_changed_writes_to_dedicated_table() {
        let db = Database::open_in_memory().expect("open");
        migrate(&db).expect("migrate");
        let ingester = QueryIngester::new(db);
        let raw = r#"DisappearingModeChanged(jid: "5511999@s.whatsapp.net", duration_seconds: 86400, ts: 1700000002)"#;
        let ev = InboundEvent::parse(EventEnvelope {
            raw: raw.into(),
            ts_unix_ms: 1700000002,
            ts_wall_ns: 0,
        });
        ingester.ingest(11, (1700000002, 0), &ev).expect("ingest");
        let mut rows = ingester
            .db()
            .query(
                "SELECT jid, duration_seconds FROM disappearing_mode_changes WHERE id = 11",
                (),
            )
            .expect("q");
        let row = rows.next().expect("row").expect("ok");
        let jid: String = row.get::<String>(0).unwrap();
        let dur: i64 = row.get::<i64>(1).unwrap();
        assert_eq!(jid, "5511999@s.whatsapp.net");
        assert_eq!(dur, 86400);
    }
}
