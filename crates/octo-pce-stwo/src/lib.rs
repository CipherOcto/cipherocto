//! STWO as a [`PceBackend`] — RFC-0859 §5.6.
//!
//! # Layer
//!
//! Layer E (per-proof-system extension) depending on the PCE boundary in
//! `octo-network`. The trait lives in `octo-network`; the implementation lives
//! here and is installed into a `VerifierEntry` by the caller.
//!
//! # What happens where
//!
//! The STWO proof type and `verify_cairo::<Blake2sMerkleChannel>` live in the
//! nightly `stwo-sys` cdylib. This adapter decodes the §5.6.1 verification
//! key, parses the proof JSON binding fields, runs the §5.6 binding checks in
//! their normative order (program identity → public inputs → system and
//! model), then calls the `stwo_verify_pce` FFI entry point, which repeats
//! parse, binding and `verify_cairo` inside the cdylib and returns the §5.6
//! codes: `0` Valid, `1` MalformedProof, `2` Invalid, `3` StatementMismatch,
//! `4` internal/panic. A caught panic (`4`) maps to `Invalid`.
//!
//! STWO's `verify_aggregate` keeps the trait default
//! `Err(PceError::NoVerifierWired(0x0001))`: `supports_recursion = Yes` is a
//! property of the STWO system, not a shipped recursive verifier.

use std::path::Path;

use octo_network::dot::pce::backend::{PceBackend, PceStatement};
use octo_network::dot::pce::proof_type::VerificationResult;
use octo_network::dot::pce::PceError;

/// The §5.6.1 STWO verification-key struct after decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StwoVerificationKey {
    /// Field 1: must be `0x0001`.
    pub version: u16,
    /// Field 2: `0` Canonical, `1` CanonicalWithoutPedersen, `2` CanonicalSmall.
    pub trace_variant: u16,
    /// Field 3: program memory values as `[u32; 8]` limbs.
    pub program: Vec<[u32; 8]>,
}

/// Why the STWO backend could not be constructed.
#[derive(Debug, thiserror::Error)]
pub enum StwoBackendError {
    #[error("stwo-sys library path rejected: {0}")]
    LibraryPath(#[from] zk_vendor::LibraryPathError),
    #[error("failed to load stwo-sys library at {path}: {source}")]
    LoadFailed {
        path: std::path::PathBuf,
        #[source]
        source: libloading::Error,
    },
    #[error("symbol `stwo_verify_pce` not found in stwo-sys library")]
    SymbolMissing(#[source] libloading::Error),
}

/// The `stwo_verify_pce` FFI signature.
type VerifyPceFn =
    unsafe extern "C" fn(*const u8, usize, *const u8, usize, *const u8, usize) -> i32;

/// A [`PceBackend`] backed by the `stwo-sys` cdylib.
pub struct StwoBackend {
    verify_pce: VerifyPceFn,
    /// Keeps the library mapped while `verify_pce` is callable. `None` in
    /// tests that inject a function pointer.
    _library: Option<libloading::Library>,
}

impl StwoBackend {
    /// Load the STWO cdylib through `zk-vendor`'s trusted-path resolution.
    pub fn load() -> Result<Self, StwoBackendError> {
        let path = zk_vendor::default_library_path();
        Self::load_from(&path)
    }

    /// Load the STWO cdylib at an explicit path (validated by
    /// `zk_vendor::validate_library_path`).
    pub fn load_from(path: &Path) -> Result<Self, StwoBackendError> {
        zk_vendor::validate_library_path(path)?;
        // SAFETY: `Library::new` is safe to call; the loaded object is held
        // for as long as the function pointer stored beside it.
        let library = unsafe { libloading::Library::new(path) }.map_err(|source| {
            StwoBackendError::LoadFailed {
                path: path.to_path_buf(),
                source,
            }
        })?;
        // SAFETY: the symbol is a plain C function pointer valid for the
        // lifetime of the mapped library; we copy it out as a function pointer.
        let verify_pce: VerifyPceFn = unsafe {
            *library
                .get::<VerifyPceFn>(b"stwo_verify_pce\0")
                .map_err(StwoBackendError::SymbolMissing)?
        };
        Ok(Self {
            verify_pce,
            _library: Some(library),
        })
    }

    /// Construct a backend over an injected verifier function, for tests.
    #[must_use]
    pub fn with_verifier_fn(verify_pce: VerifyPceFn) -> Self {
        Self {
            verify_pce,
            _library: None,
        }
    }
}

impl std::fmt::Debug for StwoBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StwoBackend")
            .field("library_loaded", &self._library.is_some())
            .finish()
    }
}

impl PceBackend for StwoBackend {
    fn verify_proof(
        &self,
        verification_key: &[u8],
        statement: &PceStatement,
        proof_blob: &[u8],
    ) -> Result<VerificationResult, PceError> {
        let vk = decode_stwo_vk(verification_key)?;
        let binding = ProofBindingFields::parse(proof_blob)?;
        check_binding(&vk, &binding, statement)?;
        let statement_bytes = statement.to_bytes();
        // SAFETY: all three slices are live for the call; the FFI copies what
        // it needs and never stores the pointers.
        let code = unsafe {
            (self.verify_pce)(
                proof_blob.as_ptr(),
                proof_blob.len(),
                statement_bytes.as_ptr(),
                statement_bytes.len(),
                verification_key.as_ptr(),
                verification_key.len(),
            )
        };
        map_ffi_code(code)
    }
}

/// Decode the §5.6.1 STWO verification-key DCS struct (field ids 1–3).
///
/// A malformed key is `MalformedProof("malformed STWO verification key")`.
pub fn decode_stwo_vk(bytes: &[u8]) -> Result<StwoVerificationKey, PceError> {
    decode_stwo_vk_inner(bytes)
        .ok_or_else(|| PceError::MalformedProof("malformed STWO verification key".into()))
}

fn decode_stwo_vk_inner(bytes: &[u8]) -> Option<StwoVerificationKey> {
    let mut cursor = Cursor::new(bytes);
    cursor.field_id(1)?;
    let version = cursor.u16()?;
    if version != 0x0001 {
        return None;
    }
    cursor.field_id(2)?;
    let trace_variant = cursor.u16()?;
    if trace_variant > 2 {
        return None;
    }
    cursor.field_id(3)?;
    let count = cursor.u32()? as usize;
    if count == 0 || count.saturating_mul(32) > cursor.remaining() {
        return None;
    }
    let mut program = Vec::with_capacity(count);
    for _ in 0..count {
        let bytes = cursor.take(32)?;
        program.push(words_from_leaf_bytes(bytes)?);
    }
    if !cursor.finish() {
        return None;
    }
    Some(StwoVerificationKey {
        version,
        trace_variant,
        program,
    })
}

fn words_from_leaf_bytes(bytes: &[u8]) -> Option<[u32; 8]> {
    if bytes.len() != 32 {
        return None;
    }
    let mut words = [0u32; 8];
    for (i, word) in words.iter_mut().enumerate() {
        *word = u32::from_be_bytes([
            bytes[i * 4],
            bytes[i * 4 + 1],
            bytes[i * 4 + 2],
            bytes[i * 4 + 3],
        ]);
    }
    Some(words)
}

/// The proof JSON fields the §5.6 binding checks read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofBindingFields {
    /// `preprocessed_trace_variant`: 0 Canonical, 1 CanonicalWithoutPedersen,
    /// 2 CanonicalSmall.
    pub trace_variant: u16,
    /// `claim.public_data.public_memory.program` values in order.
    pub program: Vec<[u32; 8]>,
    /// `claim.public_data.public_memory.output` values in order.
    pub output: Vec<[u32; 8]>,
}

impl ProofBindingFields {
    /// Parse the binding fields out of the proof JSON.
    ///
    /// Any parse failure or missing/mis-shaped binding field is
    /// `MalformedProof("invalid STWO proof JSON")`.
    pub fn parse(proof_blob: &[u8]) -> Result<Self, PceError> {
        Self::parse_inner(proof_blob)
            .ok_or_else(|| PceError::MalformedProof("invalid STWO proof JSON".into()))
    }

    fn parse_inner(proof_blob: &[u8]) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_slice(proof_blob).ok()?;
        let trace_variant = match value.get("preprocessed_trace_variant")?.as_str()? {
            "canonical" => 0,
            "canonical_without_pedersen" => 1,
            "canonical_small" => 2,
            _ => return None,
        };
        let public_memory = value
            .get("claim")?
            .get("public_data")?
            .get("public_memory")?;
        let program = parse_memory_section(public_memory.get("program")?)?;
        let output = parse_memory_section(public_memory.get("output")?)?;
        Some(Self {
            trace_variant,
            program,
            output,
        })
    }
}

fn parse_memory_section(value: &serde_json::Value) -> Option<Vec<[u32; 8]>> {
    let entries = value.as_array()?;
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let pair = entry.as_array()?;
        if pair.len() != 2 {
            return None;
        }
        // pair[0] is the memory id (u32); the value is the 8-limb [`u32; 8`].
        let _id = pair[0].as_u64()?;
        let limbs = pair[1].as_array()?;
        if limbs.len() != 8 {
            return None;
        }
        let mut words = [0u32; 8];
        for (i, limb) in limbs.iter().enumerate() {
            words[i] = u32::try_from(limb.as_u64()?).ok()?;
        }
        out.push(words);
    }
    Some(out)
}

/// Run the §5.6 binding checks in their normative order: program identity,
/// then public inputs, then system and model.
pub fn check_binding(
    vk: &StwoVerificationKey,
    proof: &ProofBindingFields,
    statement: &PceStatement,
) -> Result<(), PceError> {
    // 1. Program identity.
    if proof.trace_variant != vk.trace_variant || proof.program != vk.program {
        return Err(PceError::StatementMismatch("STWO program identity".into()));
    }
    // 2. Public inputs.
    if proof.output.len() != statement.public_inputs.len() {
        return Err(PceError::StatementMismatch("STWO public inputs".into()));
    }
    for (i, leaf) in statement.public_inputs.iter().enumerate() {
        if words_from_leaf_bytes(leaf) != Some(proof.output[i]) {
            return Err(PceError::StatementMismatch("STWO public inputs".into()));
        }
    }
    // 3. System and model.
    if statement.proof_system_id != 0x0001 || statement.execution_model != 0x0001 {
        return Err(PceError::StatementMismatch(
            "STWO proof system or execution model".into(),
        ));
    }
    Ok(())
}

/// Map the §5.6 FFI code to a verdict or refusal.
///
/// `0` Valid, `2` Invalid, `4` (caught panic) Invalid; `1` MalformedProof and
/// `3` StatementMismatch are refusals; an unknown code is a refusal, never
/// `Valid`.
pub fn map_ffi_code(code: i32) -> Result<VerificationResult, PceError> {
    match code {
        0 => Ok(VerificationResult::Valid),
        2 | 4 => Ok(VerificationResult::Invalid),
        1 => Err(PceError::MalformedProof(
            "STWO verifier rejected a malformed proof or key".into(),
        )),
        3 => Err(PceError::StatementMismatch(
            "STWO verifier reported a statement mismatch".into(),
        )),
        other => Err(PceError::MalformedProof(format!(
            "unknown STWO verifier code {other}"
        ))),
    }
}

struct Cursor<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(n)?;
        if end > self.data.len() {
            return None;
        }
        let out = &self.data[self.offset..end];
        self.offset = end;
        Some(out)
    }

    fn field_id(&mut self, expected: u32) -> Option<()> {
        let bytes = self.take(4)?;
        let id = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if id != expected {
            return None;
        }
        Some(())
    }

    fn u16(&mut self) -> Option<u16> {
        let bytes = self.take(2)?;
        Some(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        let bytes = self.take(4)?;
        Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn finish(&self) -> bool {
        self.offset == self.data.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_vk(trace_variant: u16, program: &[[u32; 8]]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&0x0001u16.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&trace_variant.to_be_bytes());
        out.extend_from_slice(&3u32.to_be_bytes());
        out.extend_from_slice(&(program.len() as u32).to_be_bytes());
        for words in program {
            for word in words {
                out.extend_from_slice(&word.to_be_bytes());
            }
        }
        out
    }

    fn leaf_words(leaf: [u8; 32]) -> [u32; 8] {
        words_from_leaf_bytes(&leaf).unwrap()
    }

    fn proof_json(trace_variant: &str, program: &[[u32; 8]], output: &[[u32; 8]]) -> Vec<u8> {
        let program: Vec<serde_json::Value> = program
            .iter()
            .map(|w| serde_json::json!([1u32, w]))
            .collect();
        let output: Vec<serde_json::Value> = output
            .iter()
            .map(|w| serde_json::json!([1u32, w]))
            .collect();
        serde_json::to_vec(&serde_json::json!({
            "claim": {
                "public_data": {
                    "public_memory": {
                        "program": program,
                        "output": output,
                    }
                }
            },
            "preprocessed_trace_variant": trace_variant,
        }))
        .unwrap()
    }

    #[test]
    fn vk_and_proof_binding_accept_and_refuse_in_order() {
        let program = [[1u32; 8]];
        let leaf = [0xAAu8; 32];
        let vk = decode_stwo_vk(&build_vk(0, &program)).unwrap();
        assert_eq!(vk.version, 1);
        assert_eq!(vk.trace_variant, 0);
        let statement = PceStatement {
            proof_system_id: 0x0001,
            execution_model: 0x0001,
            public_inputs: vec![leaf],
        };
        let good =
            ProofBindingFields::parse(&proof_json("canonical", &program, &[leaf_words(leaf)]))
                .unwrap();
        assert!(check_binding(&vk, &good, &statement).is_ok());

        // Program identity mismatch comes before public-input mismatch.
        let bad_program =
            ProofBindingFields::parse(&proof_json("canonical", &[[9u32; 8]], &[])).unwrap();
        assert!(matches!(
            check_binding(&vk, &bad_program, &statement),
            Err(PceError::StatementMismatch(m)) if m.contains("program identity")
        ));

        // Wrong trace variant is program identity.
        let bad_variant = ProofBindingFields::parse(&proof_json(
            "canonical_small",
            &program,
            &[leaf_words(leaf)],
        ))
        .unwrap();
        assert!(matches!(
            check_binding(&vk, &bad_variant, &statement),
            Err(PceError::StatementMismatch(m)) if m.contains("program identity")
        ));

        // Wrong public inputs.
        let wrong_input =
            ProofBindingFields::parse(&proof_json("canonical", &program, &[[0xBBu32; 8]])).unwrap();
        assert!(matches!(
            check_binding(&vk, &wrong_input, &statement),
            Err(PceError::StatementMismatch(m)) if m.contains("public inputs")
        ));

        // Wrong system/model is last.
        let mut bad_statement = statement.clone();
        bad_statement.proof_system_id = 0x0002;
        assert!(matches!(
            check_binding(&vk, &good, &bad_statement),
            Err(PceError::StatementMismatch(m)) if m.contains("system")
        ));
        let mut bad_statement = statement;
        bad_statement.execution_model = 0x0005;
        assert!(matches!(
            check_binding(&vk, &good, &bad_statement),
            Err(PceError::StatementMismatch(m)) if m.contains("system")
        ));
    }

    #[test]
    fn malformed_vk_and_json_report_named_errors() {
        assert!(matches!(
            decode_stwo_vk(&[0u8; 4]),
            Err(PceError::MalformedProof(m)) if m == "malformed STWO verification key"
        ));
        assert!(matches!(
            ProofBindingFields::parse(b"not json"),
            Err(PceError::MalformedProof(m)) if m == "invalid STWO proof JSON"
        ));
        assert!(matches!(
            ProofBindingFields::parse(br#"{"claim": {}}"#),
            Err(PceError::MalformedProof(m)) if m == "invalid STWO proof JSON"
        ));
    }

    #[test]
    fn ffi_codes_map_to_verdicts_and_refusals() {
        assert_eq!(map_ffi_code(0).unwrap(), VerificationResult::Valid);
        assert_eq!(map_ffi_code(2).unwrap(), VerificationResult::Invalid);
        assert_eq!(map_ffi_code(4).unwrap(), VerificationResult::Invalid);
        assert!(matches!(map_ffi_code(1), Err(PceError::MalformedProof(_))));
        assert!(matches!(
            map_ffi_code(3),
            Err(PceError::StatementMismatch(_))
        ));
        assert!(matches!(map_ffi_code(99), Err(PceError::MalformedProof(_))));
    }

    #[test]
    fn backend_maps_the_injected_verifier_verdict() {
        unsafe extern "C" fn valid(
            _: *const u8,
            _: usize,
            _: *const u8,
            _: usize,
            _: *const u8,
            _: usize,
        ) -> i32 {
            0
        }
        unsafe extern "C" fn invalid(
            _: *const u8,
            _: usize,
            _: *const u8,
            _: usize,
            _: *const u8,
            _: usize,
        ) -> i32 {
            2
        }
        let program = [[1u32; 8]];
        let leaf = [0xAAu8; 32];
        let statement = PceStatement {
            proof_system_id: 0x0001,
            execution_model: 0x0001,
            public_inputs: vec![leaf],
        };
        let vk = build_vk(0, &program);
        let proof = proof_json("canonical", &program, &[leaf_words(leaf)]);

        let backend = StwoBackend::with_verifier_fn(valid);
        assert_eq!(
            backend.verify_proof(&vk, &statement, &proof).unwrap(),
            VerificationResult::Valid
        );
        let backend = StwoBackend::with_verifier_fn(invalid);
        assert_eq!(
            backend.verify_proof(&vk, &statement, &proof).unwrap(),
            VerificationResult::Invalid
        );
    }
}
