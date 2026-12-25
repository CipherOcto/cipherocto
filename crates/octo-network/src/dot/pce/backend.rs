//! Verifier Backend Boundary (RFC-0859 §5.6)
//!
//! One trait in core; per-system adapters live in extension crates and are
//! registered in a [`crate::dot::pce::registry::VerifierEntry`].

use crate::dot::pce::aggregate::AggregatedProof;
use crate::dot::pce::error::PceError;
use crate::dot::pce::proof_type::VerificationResult;

/// Domain-separation label for the canonical backend statement bytes
/// (RFC-0859 §5.6).
pub const PCE_STATEMENT_DOMAIN: &[u8] = b"cipherocto/pce/statement/v1";

/// Canonical verification statement handed to a backend (RFC-0859 §5.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PceStatement {
    pub proof_system_id: u16,
    pub execution_model: u16,
    pub public_inputs: Vec<[u8; 32]>,
}

impl PceStatement {
    /// Encode the statement bytes a backend FFI receives (RFC-0859 §5.6).
    ///
    /// `PCE_STATEMENT_DOMAIN || dcs_struct(fields 1–3)`: field 1
    /// `proof_system_id` (u16 big-endian), field 2 `execution_model` (u16
    /// big-endian), field 3 `public_inputs` (`DVEC<32-byte>`).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            PCE_STATEMENT_DOMAIN.len() + 6 + 6 + 4 + 4 + 32 * self.public_inputs.len(),
        );
        out.extend_from_slice(PCE_STATEMENT_DOMAIN);
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&self.proof_system_id.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&self.execution_model.to_be_bytes());
        out.extend_from_slice(&3u32.to_be_bytes());
        out.extend_from_slice(&(self.public_inputs.len() as u32).to_be_bytes());
        for leaf in &self.public_inputs {
            out.extend_from_slice(leaf);
        }
        out
    }
}

/// A proof-system backend (RFC-0859 §5.6).
///
/// Implementors are Layer D/E extension crates; `octo-network` never depends
/// on a concrete backend. `Debug + Send + Sync` are required because a
/// registry entry holds an `Arc<dyn PceBackend>`.
pub trait PceBackend: std::fmt::Debug + Send + Sync {
    /// Verify a non-`Recursive` `proof_blob` against `verification_key` and
    /// `statement`.
    ///
    /// A backend that receives `statement.execution_model == Recursive` here
    /// MUST return `Err(PceError::StatementMismatch(...))` and never `Valid`;
    /// `verify_pce` routes `Recursive` PCEs to `verify_aggregate`.
    fn verify_proof(
        &self,
        verification_key: &[u8],
        statement: &PceStatement,
        proof_blob: &[u8],
    ) -> Result<VerificationResult, PceError>;

    /// Verify an `AggregatedProof` against `verification_key` (RFC-0859 §7.4).
    ///
    /// The default reports that no recursive verifier is wired for the
    /// aggregate's system.
    fn verify_aggregate(
        &self,
        _verification_key: &[u8],
        aggregate: &AggregatedProof,
    ) -> Result<VerificationResult, PceError> {
        Err(PceError::NoVerifierWired(aggregate.aggregation_system))
    }
}
