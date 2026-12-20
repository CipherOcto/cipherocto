//! Deterministic Proof Substrate (DPS) — RFC-0854
//!
//! Provides deterministic proof generation, verification, and aggregation
//! with protocol-level proof attachment and canonical proof boundaries.
//!
//! # No proof-system backends live here
//!
//! RFC-0854's earlier drafts called for a concrete `DeterministicProofSystem`
//! trait and STARK (STWO) and PLONK backends. What landed was two stubs whose
//! `prove` hashed its inputs into a zero-padded blob and whose `verify`
//! returned `Ok(true)` for any proof of at least 32 bytes — so the round trip
//! looked like a working proof system and answered "valid" for arbitrary
//! bytes. They were first made to refuse, then removed: nothing outside their
//! own directory referenced them, and the tree already carries a real STWO
//! verifier at `crates/zk-vendor/stwo-sys`. A second proof-system abstraction
//! with no implementation is a parallel abstraction, not an extension point.
//!
//! What remains is the part that has consumers: commitment-carrying envelopes,
//! the verifier registry, recursive aggregation, and the witness shapes.
//! A real backend belongs on the existing STWO path, not on a resurrected
//! trait.

pub mod envelope;
pub mod error;
pub mod recursive;
pub mod suite;
pub mod verifier;
pub mod witness;

pub use envelope::ProofCarryingEnvelope;
pub use error::DpsError;
pub use recursive::{
    AggregatedProof, AggregationMethod, AggregationRegistry, AggregationRole, RecursiveAggregator,
    DEFAULT_MAX_AGGREGATION_DEPTH,
};
pub use suite::{ProofCircuitModel, ProofExecutionClass, ProofSuite, ProofSuiteId, ProofSystemId};
pub use verifier::{VerifierEntry, VerifierRegistry};
pub use witness::{Witness, WitnessInput};
