//! ProofCarryingEnvelope — RFC-0854 §4 / RFC-0859 §2
//!
//! The canonical type lives in `crate::dot::pce::envelope`; this module
//! re-exports it so DPS callers keep one definition and one set of rules.

pub use crate::dot::pce::envelope::ProofCarryingEnvelope;
pub use crate::dot::pce::MAX_PROOF_BLOB_SIZE;
