//! The agent id's derivation — one implementation, used by every caller.
//!
//! RFC-0011-c §9.10: an `agent_id` is a deterministic function of the
//! agent's manifest and its holder DID. The derivation is UUIDv5 over
//! `<manifest_digest>:<holder_did>` in a fixed namespace.
//!
//! **Why this module exists.** The derivation was a private function in
//! `cli_fns`, so the registry migration (RFC-0873 Rules F10/F11) had to
//! recompute an `agent_id` it could not call — and a second,
//! hand-written copy of the derivation is a second chance to spell it
//! differently, which would silently re-key every agent in the
//! registry. There is one derivation here, and both the register path
//! and the migration call it.
//!
//! **What the rewrite does to the id.** RFC-0873 Rule F10: a content
//! address moves when the value it addresses moves. The holder DID is
//! inside the derivation's input, so rewriting the holder DID to the
//! canonical form moves the `agent_id` — and the old-to-new mapping is
//! what lets a caller find the agent under the id it knew.

use uuid::Uuid;

use crate::agent::AgentManifest;

/// The UUID namespace the agent id is derived in.
///
/// The RFC 4122 §4.3 **URL namespace**, verbatim: `6ba7b811-9dad-11d1-80b4-
/// 00c04fd430c8`. It is not salted with a domain tag — the value is
/// exactly the RFC's own, and it is stated here so that a reader can
/// check it against the RFC rather than trust this file.
#[must_use]
pub fn agent_namespace() -> Uuid {
    Uuid::parse_str("6ba7b811-9dad-11d1-80b4-00c04fd430c8")
        .expect("RFC 4122 URL namespace UUID is well-formed")
}

/// The `agent_id` of an agent with this manifest and this holder DID.
///
/// The name the derivation hashes is `<manifest_digest>:<holder_did>`.
#[must_use]
pub fn derive_agent_id(manifest_digest_hex: &str, holder_did: &str) -> Uuid {
    let name = format!("{manifest_digest_hex}:{holder_did}");
    Uuid::new_v5(&agent_namespace(), name.as_bytes())
}

/// The `agent_id` of an agent, from its manifest and holder DID.
#[must_use]
pub fn agent_id_for(manifest: &AgentManifest, holder_did: &str) -> Uuid {
    derive_agent_id(&manifest.digest_hex(), holder_did)
}
