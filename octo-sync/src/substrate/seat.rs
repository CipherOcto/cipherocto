//! The lease layer's view of the canonical seat.
//!
//! Two mechanisms elect into the shard seat: the tally mechanism in
//! `octo-coordinator-types` and the lease mechanism here. They are separate
//! mechanisms over one seat, and the canonical identity of that seat — plus the
//! binding that names who holds it from which epoch — lives in the core
//! (`octo-coordinator-types::binding`).
//!
//! This module is the one-way adapter. `octo-sync` converts its lease record
//! into the core's [`SeatBinding`]; the core never learns about `ShardKey`,
//! `WriterNodeId`, or an HLC.
//!
//! # What the adapter does not do
//!
//! It does not tie-break. A [`WriterIdentity`] carries both a `term` and an
//! `elected_at_hlc`, and two leases can share a term with different HLCs. The
//! core refuses same-epoch-different-holders as ambiguous rather than inventing
//! an order, so resolving that is the lease layer's job: it must hand this
//! module a record whose term already reflects the ordering its HLC established.
//! Callers that want the ambiguity surfaced rather than hidden get it from
//! [`SeatBinding::current`].
//!
//! # Layer discipline
//!
//! `octo-sync` (Layer B-substrate) → `octo-coordinator-types` (Layer B). One-way:
//! the core has no dependency on this crate and must never acquire one.

use octo_coordinator_types::binding::{BindingError, SeatBinding};
use octo_coordinator_types::candidacy::{ScopeId, ScopeKind};

use super::ids::ShardKey;
use super::state::WriterIdentity;

impl ShardKey {
    /// The canonical seat this shard key names.
    ///
    /// A shard key is a 32-byte subject and nothing else, so the mapping is the
    /// identity on the subject plus the `SHARD` kind. No hashing happens here:
    /// `ShardKey::derive_canonical` already produced the subject, and re-deriving
    /// it would make the two derivations disagreeable in principle.
    #[must_use]
    pub const fn scope(&self) -> ScopeId {
        ScopeId::new(ScopeKind::SHARD, self.0)
    }
}

/// The binding a writer lease asserts.
///
/// # Errors
/// [`BindingError::ZeroEpoch`] when the lease carries term zero. An acquired
/// lease never does — `Cluster::try_acquire_leader` increments from an absent
/// term, so the first term is 1 — so this fires only on a record that was
/// constructed rather than elected, which is exactly the record that must not
/// be advertised as a real writer.
pub fn lease_binding(lease: &WriterIdentity) -> Result<SeatBinding, BindingError> {
    SeatBinding::new(lease.shard_key.scope(), lease.writer_node_id.0, lease.term)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::substrate::hlc::HlcTimestamp;
    use crate::substrate::ids::{ShardMissionId, WriterNodeId};

    fn lease(node: u8, term: u64, shard: u8) -> WriterIdentity {
        let writer_node_id = WriterNodeId([node; 32]);
        WriterIdentity {
            writer_node_id,
            mission_id: ShardMissionId([0u8; 32]),
            term,
            elected_at_hlc: HlcTimestamp {
                physical_ms: 1_700_000_000_000,
                logical: 0,
                writer_node_id,
            },
            shard_key: ShardKey([shard; 32]),
        }
    }

    #[test]
    fn a_shard_key_names_the_shard_seat_over_its_own_subject() {
        let scope = ShardKey([9u8; 32]).scope();
        assert_eq!(scope.kind, ScopeKind::SHARD);
        assert_eq!(scope.subject, [9u8; 32]);
    }

    #[test]
    fn a_lease_binds_the_seat_at_its_term() {
        let binding = lease_binding(&lease(1, 7, 3)).unwrap();
        assert_eq!(binding.scope, ShardKey([3u8; 32]).scope());
        assert_eq!(binding.holder, [1u8; 32]);
        assert_eq!(binding.epoch, 7);
    }

    #[test]
    fn a_lease_at_term_zero_cannot_bind() {
        assert_eq!(
            lease_binding(&lease(1, 0, 3)).unwrap_err(),
            BindingError::ZeroEpoch
        );
    }

    #[test]
    fn a_later_term_supersedes_an_earlier_one_on_the_same_shard() {
        let old = lease_binding(&lease(1, 2, 3)).unwrap();
        let new = lease_binding(&lease(2, 5, 3)).unwrap();
        assert!(new.supersedes(&old).unwrap());
        assert!(!old.supersedes(&new).unwrap());
    }

    #[test]
    fn two_leases_on_one_shard_at_one_term_are_refused_not_ranked() {
        // The lease layer owns the HLC that orders these. The adapter must not
        // invent an order of its own, so the core refuses them.
        let a = lease_binding(&lease(1, 4, 3)).unwrap();
        let b = lease_binding(&lease(2, 4, 3)).unwrap();
        assert_eq!(
            a.supersedes(&b).unwrap_err(),
            BindingError::AmbiguousEpoch { epoch: 4 }
        );
    }

    #[test]
    fn bindings_for_different_shards_do_not_compete() {
        let a = lease_binding(&lease(1, 4, 3)).unwrap();
        let b = lease_binding(&lease(1, 9, 4)).unwrap();
        assert!(matches!(
            a.supersedes(&b).unwrap_err(),
            BindingError::ScopeMismatch { .. }
        ));
    }
}
