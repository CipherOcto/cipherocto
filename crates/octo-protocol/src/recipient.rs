//! Recipient reference (RFC-0871 §Data Structures, amended by RFC-0876).
//!
//! Four variants: direct node-id, domain-scoped fan-out, mesh broadcast, or a
//! **named recipient** — one node, named by the canonical DID that node derives
//! from its own node id. No central enum for the underlying target — `Direct`
//! carries the raw 32-byte node id; `Domain` and `Named` carry a WireDid
//! (canonical per RFC-0010).
//!
//! **The wire order is load-bearing (RFC-0876 §Data Structures).** Borsh's
//! `derive` encodes an enum variant as its *declaration index* unless the
//! variant carries an explicit `#[borsh(discriminant = …)]` attribute.
//! `RecipientRef` carries neither, so `Direct` = `0`, `Domain` = `1`,
//! `Broadcast` = `2` and `Named` = `3`. `Named` MUST therefore be **appended
//! last**, and no `#[borsh(discriminant = …)]` attribute may ever be added to
//! this enum — either would renumber the existing variants and change the wire
//! form of every already-encoded envelope.

use borsh::{BorshDeserialize, BorshSerialize};

use octo_ident::WireDid;

/// Where the envelope should be routed. Per RFC-0871 §Data Structures:
/// - `Direct([u8; 32])`: a specific node id.
/// - `Domain(WireDid)`: any node serving the given DID's domain (fan-out).
/// - `Broadcast`: mesh-wide broadcast.
/// - `Named(WireDid)`: the one node whose canonical DID is this value.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub enum RecipientRef {
    /// Specific 32-byte node id.
    Direct([u8; 32]),
    /// Any node serving the given DID's domain — a **fan-out scope**.
    ///
    /// **Form (RFC-0872):** the canonical DID —
    /// `did:octo:z<base58btc(blake3(BINDING_DOMAIN || public_key))>` — the
    /// RFC-0010 name form. A domain is a *name*, and the hash form is the
    /// name; the signature form is a different value for the same key.
    ///
    /// **A domain is a fan-out scope, not a governance domain, and it is not
    /// a named recipient (RFC-0876 §Roles and Authorities).** Its meaning is
    /// unchanged by RFC-0876: it still names a *set* of nodes, not one. The
    /// recipient check of a node's envelope path refuses it — the rule is
    /// single and fail-closed (RFC-0875 Rule G5.11 as amended by RFC-0876
    /// Rule G5.20) — because a receiver can never recover a node id from a
    /// domain slot and fan-out is not what a node's envelope path admits.
    Domain(WireDid),
    /// Mesh-wide broadcast.
    Broadcast,
    /// The one node whose canonical DID is this value (RFC-0876).
    ///
    /// **Form (RFC-0873 Rule F1):** the canonical DID —
    /// `did:octo:z<base58btc(blake3(BINDING_DOMAIN ‖ public_key))>` — the
    /// RFC-0010 identity form. A `Named` slot names **one node**, by that
    /// node's canonical DID; it is not a fan-out scope and it is not a
    /// governance domain.
    ///
    /// The named DID is the one the named node derives from its own node id
    /// (`canonical_did_from_key(node_id)`); the receiver compares the slot's
    /// **raw bytes** with its own canonical DID and never records a `Named`
    /// value as an identity it has not verified (RFC-0873 Rule F8).
    ///
    /// The named form is **request-only** (RFC-0876 Rule G5.18): a response is
    /// addressed to `RecipientRef::Direct` of the requester's node id.
    ///
    /// **Wire order:** this variant is appended last and carries borsh index
    /// `3`; the three existing variants keep the indices `0`, `1` and `2`.
    Named(WireDid),
}

impl RecipientRef {
    /// True if this recipient is a direct node address (no fan-out).
    #[must_use]
    pub fn is_direct(&self) -> bool {
        matches!(self, RecipientRef::Direct(_))
    }

    /// True if this recipient triggers mesh fan-out (`Domain` or `Broadcast`).
    ///
    /// The named form is **not** a fan-out: it names exactly one node
    /// (RFC-0876 Rule G5.18), so `Named` is neither `is_direct` nor
    /// `is_fanout`.
    #[must_use]
    pub fn is_fanout(&self) -> bool {
        matches!(self, RecipientRef::Domain(_) | RecipientRef::Broadcast)
    }

    /// True if this recipient is the **named** form — one node named by its
    /// canonical DID (RFC-0876 §Data Structures).
    #[must_use]
    pub fn is_named(&self) -> bool {
        matches!(self, RecipientRef::Named(_))
    }

    /// The canonical DID this named recipient names, if it is the named form.
    ///
    /// Additive accessor for the named form (RFC-0876): the slot is an
    /// identity field, so the value is returned as it was received — the
    /// caller compares it, and never records it as an identity it has not
    /// verified (RFC-0873 Rule F8).
    #[must_use]
    pub fn named_did(&self) -> Option<&WireDid> {
        match self {
            RecipientRef::Named(did) => Some(did),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borsh_round_trip_direct() {
        let r = RecipientRef::Direct([0xab; 32]);
        let bytes = borsh::to_vec(&r).unwrap();
        let back: RecipientRef = borsh::from_slice(&bytes).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn borsh_round_trip_broadcast() {
        let r = RecipientRef::Broadcast;
        let bytes = borsh::to_vec(&r).unwrap();
        let back: RecipientRef = borsh::from_slice(&bytes).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn fanout_classification() {
        let d = RecipientRef::Direct([0; 32]);
        assert!(d.is_direct());
        assert!(!d.is_fanout());
        let b = RecipientRef::Broadcast;
        assert!(!b.is_direct());
        assert!(b.is_fanout());
    }

    /// RFC-0876 §Data Structures — the named form is neither a direct
    /// address nor a fan-out, and the existing variants keep their borsh
    /// indices when it is appended last.
    #[test]
    fn named_is_neither_direct_nor_fanout() {
        let named = RecipientRef::Named(octo_ident::WireDid::new(
            "did:octo:z6QsppGZb8x1nF3vJ9kLpQrS7tUvWxYz2aBcDeFgHiJk".to_owned(),
        ));
        assert!(named.is_named());
        assert!(!named.is_direct());
        assert!(!named.is_fanout());
        assert!(named.named_did().is_some());
        assert!(RecipientRef::Direct([0; 32]).named_did().is_none());
        assert!(RecipientRef::Broadcast.named_did().is_none());
    }

    /// RFC-0876 §Data Structures — the borsh variant indices of the three
    /// pre-existing variants do not change when `Named` is appended last.
    #[test]
    fn the_existing_borsh_indices_are_unchanged() {
        assert_eq!(
            borsh::to_vec(&RecipientRef::Direct([0xab; 32])).unwrap()[0],
            0
        );
        let domain = RecipientRef::Domain(octo_ident::WireDid::new(
            "did:octo:z6QsppGZb8x1nF3vJ9kLpQrS7tUvWxYz2aBcDeFgHiJk".to_owned(),
        ));
        assert_eq!(borsh::to_vec(&domain).unwrap()[0], 1);
        assert_eq!(borsh::to_vec(&RecipientRef::Broadcast).unwrap()[0], 2);
        let named = RecipientRef::Domain(octo_ident::WireDid::new(
            "did:octo:z6QsppGZb8x1nF3vJ9kLpQrS7tUvWxYz2aBcDeFgHiJk".to_owned(),
        ));
        assert_eq!(borsh::to_vec(&named).unwrap()[0], 1);
        let named_variant = RecipientRef::Named(octo_ident::WireDid::new(
            "did:octo:z6QsppGZb8x1nF3vJ9kLpQrS7tUvWxYz2aBcDeFgHiJk".to_owned(),
        ));
        assert_eq!(borsh::to_vec(&named_variant).unwrap()[0], 3);
        let bytes = borsh::to_vec(&named_variant).unwrap();
        let back: RecipientRef = borsh::from_slice(&bytes).unwrap();
        assert_eq!(back, named_variant);
    }
}
