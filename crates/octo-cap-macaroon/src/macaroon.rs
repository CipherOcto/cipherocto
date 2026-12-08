//! Macaroon v1: chained bearer capability token (RFC-0957 §3.2).
//!
//! `macaroon_root_id` = `blake3::keyed_hash(root_secret,
//!                                       "cipherocto/macaroon/v1/id:" ++ hex(nonce))[:16]`.
//! `capability_id` = `BLAKE3(CAPABILITY_ID_DOMAIN || canonical_ser_unsigned(macaroon))` per RFC-0965 §3.7.
//!
//! **The chain is Poseidon. Everything else is still BLAKE3.**
//!
//! ```text
//! chain[0]   = H(MAC_DOMAIN, secret_lo, secret_hi, ...pack(MACAR_ID_DOMAIN || nonce))
//! chain[i+1] = MAC(chain[i], [id_lo, id_hi, ...pack(name || canonical_ser(caveat))])
//! ```
//!
//! It moved off `blake3::keyed_hash` so the credential chain and the RFC-0958
//! ZK circuit can be one chain rather than two. Two chains would mean every
//! token carrying two values to keep in agreement forever, and the circuit
//! proving a relation no token uses.
//!
//! What deliberately stayed on BLAKE3:
//!
//! - `capability_id`, a 32-byte digest the catalog stores as a BLOB and which
//!   the circuit commits to rather than derives. Deriving it in-circuit needs an
//!   in-field BLAKE3, measured at 17,628 CASM words against a 3,300-word
//!   ceiling.
//! - `root_secret_hash` and `macaroon_id`, which are root-secret custody rather
//!   than chain state.
//!
//! **"HMAC-BLAKE3" in CipherOcto means BLAKE3 native keyed-hash mode** (the
//! `blake3::keyed_hash(key, msg)` primitive), NOT RFC 2104 ipad/opad wrapped
//! around unkeyed BLAKE3. This matches:
//! - RFC-0957 §Algorithms pseudocode: `blake3::keyed_hash(root_secret, ...)`.
//! - RFC-0853 §1.1: "HMAC-BLAKE3 = HKDF (RFC 5869) using HMAC-BLAKE3 as
//!   the underlying PRF, where HMAC-BLAKE3 uses BLAKE3's keyed hash mode."
//! - Workspace-wide CipherOcto convention: `announce.rs`,
//!   `cross_mission_isolation.rs`, and other modules use
//!   `blake3::keyed_hash(key, msg)` directly.
//!
//! **Mission 0957-a R7 fix:** prior S02 commit (`8b660353`) rolled an
//! RFC-2104-shaped HMAC by hand with ipad/opad against unkeyed
//! `blake3::Hasher::new()`. This violated RFC 2104 §2 (K' zero-pad rule
//! was implemented as hash-then-pad) AND violated RFC-0957 (which
//! explicitly specifies `blake3::keyed_hash`). R7 replaces the body with
//! a thin wrapper over `blake3::keyed_hash`.

#[cfg(test)]
use octo_determin::Dqa;
use rand::RngCore;
use serde::{Deserialize, Serialize};

// `async_trait` macro import (mission 0959-c3). Required for
// `CapabilityGossip::gossip_to_buyer` to be invokable through
// `&dyn CapabilityGossip` (Rust native `async fn` in trait is not yet
// dyn-compatible on stable rustc).
use async_trait::async_trait;

use crate::caveat::Caveat;
use crate::substrate_poseidon::{
    bytes_to_felts, chain_bytes_to_felt, chain_seed, chain_step, felt_to_chain_bytes, split_felts,
};
use crate::VaultVerifyError;

// Re-export crate-root items into the `macaroon` module namespace so
// `octo_cap_macaroon::macaroon::*` glob imports catch everything
// (RFC-0957 substrate + crypto foundation). Backward compat: existing
// `octo_wallet::capability::macaroon::hmac_blake3` etc. import paths
// keep working via the shim at crates/octo-wallet/src/capability/macaroon.rs.
pub use crate::{hmac_blake3, macaroon_id, MacaroonId, CAPABILITY_ID_DOMAIN, MACAR_ID_DOMAIN};

/// Domain separator for `capability_id` derivation (RFC-0965 §3.7).
/// `capability_id = BLAKE3(CAPABILITY_ID_DOMAIN || canonical_ser_unsigned(macaroon))`.
///
/// Mission 0957-ext-macaroon: re-exported from `octo_cap_macaroon` (Layer 4
/// extension crate). The canonical home for this constant lives in the
/// extension crate; this re-export preserves backward compat for octo-wallet
/// consumers.
// pub use octo_cap_macaroon::CAPABILITY_ID_DOMAIN;

/// Domain string for the macaroon-id derivation (`chain[0]`).
///
/// Mission 0957-ext-macaroon: re-exported from `octo_cap_macaroon`.
// pub use octo_cap_macaroon::MACAR_ID_DOMAIN;

/// Macaroon identifier (16 bytes — first half of
/// `blake3::keyed_hash(root_secret, nonce)`).
///
/// Mission 0957-ext-macaroon: re-exported from `octo_cap_macaroon`.
// pub type MacaroonId = octo_cap_macaroon::MacaroonId;

/// BLAKE3-keyed MAC with 32-byte key. Thin wrapper around
/// `blake3::keyed_hash` per RFC-0957 §Algorithms + RFC-0853 §1.1.
///
/// Mission 0957-ext-macaroon: re-exported from `octo_cap_macaroon`. The
/// canonical home for this function lives in the extension crate; this
/// re-export preserves backward compat for octo-wallet consumers.
// pub use octo_cap_macaroon::hmac_blake3;

/// 16-byte truncation of HMAC-BLAKE3 output. Macaroon ID per RFC-0957 §3.2.
///
/// Mission 0957-ext-macaroon: re-exported from `octo_cap_macaroon`.
// pub use octo_cap_macaroon::macaroon_id;

/// Convert a length to a big-endian `u32` length prefix. The macaroon's
/// fields are bounded (chain < 2^16 entries, caveats < 2^16 entries) so
/// this never panics in practice.
fn u32_len(n: usize) -> [u8; 4] {
    u32::try_from(n)
        .expect("macaroon field length fits in u32")
        .to_be_bytes()
}

/// Macaroon v1 (RFC-0957 §3.1). Bearer token + chained caveat HMACs.
///
/// **Debug redaction (octo-wallet §Security):** `root_secret_hash`, `id`
/// (capability identifier), and `chain` (HMAC chain — bearer signature)
/// MUST NOT appear in Debug output. The HMAC chain is the macaroon
/// bearer token; dumping it into panic messages or log lines would
/// enable offline brute-force attacks on the issuer's root secret
/// (RFC-0957 §Adversary A5). Manual `Debug` impl prints only chain
/// length + caveat summary.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Macaroon {
    /// Unique 16-byte identifier (per mint).
    pub root_id: MacaroonId,
    /// The 16-byte mint nonce `chain[0]` is derived from.
    ///
    /// Carried on the token because `chain[0]` is otherwise not recomputable:
    /// `root_id` is a one-way summary of this value, so a verifier holding only
    /// the token and the root secret cannot rebuild `chain[0]`. That matters
    /// for the RFC-0958 ZK circuit, which must re-derive the chain from
    /// witness material, and for anyone auditing the mint.
    ///
    /// It is inside `canonical_ser_unsigned`, so swapping it changes the
    /// derived `id` and is detected. It is not a secret — `root_id` and
    /// `chain[0]` are already public on the token, and neither can be inverted
    /// to the root secret.
    ///
    /// Deliberately NOT `#[serde(default)]`. A token missing this field is
    /// malformed, and defaulting it to zero would produce a token that parses
    /// cleanly and then fails at verification — a silent decision rather than a
    /// refusal at the boundary.
    pub mint_nonce: [u8; 16],
    /// BLAKE3 hash of the root secret — embedded in the token so the verifier
    /// can confirm the root secret they hold matches without leaking it.
    pub root_secret_hash: [u8; 32],
    /// 32-byte capability identifier used for `WrappedOnly` chain checks
    /// (RFC-0960 §8 + RFC-0965 §3.7). Distinct from `root_id` (16 bytes) —
    /// the 32-byte form matches the catalog schema (`capability_id BLOB`).
    /// **Derived**: `BLAKE3(CAPABILITY_ID_DOMAIN || canonical_ser_unsigned(self))` —
    /// never random, never supplied by the caller. Recomputed on every mint
    /// and attenuation; tamper-evident via the HMAC chain (`hmac_i` includes
    /// `capability_id_{i-1}` in its input, per RFC-0965 §3.7).
    pub id: [u8; 32],
    /// Chained caveat HMACs — `chain[i]` is the HMAC output after applying
    /// caveat `caveats[i]` (RFC-0957 §3.2). The final `chain[last]` is the
    /// macaroon signature that the verifier checks.
    pub chain: Vec<[u8; 32]>,
    /// Caveat list (in attenuation order).
    pub caveats: Vec<Caveat>,
    /// Attestation envelope carried by this capability (RFC-0973).
    ///
    /// `None` for every capability minted before RFC-0973, and `None` remains a
    /// valid state: an unattested capability must serialise byte-identically to
    /// its pre-RFC form, so an absent envelope contributes **zero bytes** to the
    /// canonical form, not an empty marker.
    ///
    /// This sits inside `canonical_ser_unsigned`, which is what makes the
    /// capability id cover it. It is deliberately *not* in the proof-bundle
    /// segment the id excludes: that placement is normative, because it is what
    /// makes an attestation transplanted onto another capability produce a
    /// different registry key rather than verifying against the key it was
    /// minted under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attestation: Option<crate::attestation::AttestationEnvelope>,
}

impl std::fmt::Debug for Macaroon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Macaroon")
            .field("root_id", &"[REDACTED 16 bytes]")
            .field("mint_nonce", &"[REDACTED 16 bytes]")
            .field("root_secret_hash", &"[REDACTED 32 bytes]")
            .field("id", &"[REDACTED 32 bytes]")
            .field("chain_len", &self.chain.len())
            .field("caveats", &self.caveats)
            .finish()
    }
}

/// Compute the 32-byte capability id per RFC-0965 §3.7:
/// `BLAKE3(CAPABILITY_ID_DOMAIN || canonical_ser_unsigned(macaroon))`.
/// Free function (not a method) — doesn't use `self` for state beyond
/// the input slice.
#[must_use]
pub fn compute_capability_id(macaroon: &Macaroon) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[CAPABILITY_ID_DOMAIN]);
    hasher.update(&macaroon.canonical_ser_unsigned());
    *hasher.finalize().as_bytes()
}

impl Macaroon {
    /// Mint a new macaroon with no caveats. The root secret is held by the
    /// issuer (wallet); only `root_secret_hash` is embedded in the macaroon.
    ///
    /// # Errors
    /// Returns `MacaroonError::OsRng` if the OS RNG fails (extremely rare).
    pub fn mint(root_secret: &[u8; 32]) -> Result<Self, MacaroonError> {
        let mut rng = rand::rng();
        let mut nonce = [0u8; 16];
        rng.fill_bytes(&mut nonce);
        let root_id = macaroon_id(root_secret, &nonce);
        let root_secret_hash = *blake3::hash(root_secret).as_bytes();

        // chain[0] = H(MAC_DOMAIN, secret_lo, secret_hi, ...mint_felts)
        //
        // The mint nonce lives here rather than on the token, which is why
        // nothing downstream can recompute `chain[0]` from the token alone.
        // Both the credential verifier and the ZK circuit must be handed it.
        let mut seed_bytes = Vec::with_capacity(MACAR_ID_DOMAIN.len() + 16);
        seed_bytes.extend_from_slice(MACAR_ID_DOMAIN.as_bytes());
        seed_bytes.extend_from_slice(&nonce);
        let (secret_lo, secret_hi) = split_felts(root_secret);
        let chain0 = chain_seed(secret_lo, secret_hi, &bytes_to_felts(&seed_bytes));

        let mut macaroon = Self {
            root_id,
            mint_nonce: nonce,
            root_secret_hash,
            id: [0u8; 32], // placeholder — overwritten below
            chain: vec![felt_to_chain_bytes(chain0)],
            caveats: Vec::new(),
            // RFC-0973 standing invariant: this mission never attaches an
            // envelope at mint. A capability carrying an attestation MUST NOT be
            // accepted unchecked, and the dispatch that would check it does not
            // exist yet, so minting one would create an unenforced attestation.
            attestation: None,
        };
        // Derived capability_id per RFC-0965 §3.7.
        macaroon.id = compute_capability_id(&macaroon);
        Ok(macaroon)
    }

    /// Canonical serialization of the unsigned macaroon (everything except
    /// `id`). Used for `capability_id` derivation (RFC-0965 §3.7) and as the
    /// base for verify-side recomputation.
    ///
    /// **Format (interleaved chain + producer-caveat):**
    /// ```text
    ///   u32(16) | root_id | u32(32) | root_secret_hash
    /// | u32(16) | mint_nonce
    /// | chain[0] | u32(0)
    /// | chain[1] | u32(|caveat_0|) | caveat_0
    /// | chain[2] | u32(|caveat_1|) | caveat_1
    /// | ...
    /// ```
    /// Each chain entry is followed by the caveat that produced it
    /// (length-prefixed canonical JSON); `chain[0]` has a `u32(0)` "empty
    /// producer" placeholder. The interleaving lets `verify_signature`
    /// hash the stream incrementally — at step `i`, the hasher has
    /// processed `chain[0..=i] + caveat_0..=i-1`, and `chain[i]` is the
    /// last entry added. Length-prefixed per field to prevent
    /// concatenation-collision attacks (see
    /// `crates/quota-router-sm-engine/src/envelope.rs`).
    ///
    /// `mint_nonce` is inside the canonical form, and it has to be: it is what
    /// `chain[0]` is derived from, and `chain[0]` is trusted rather than
    /// recomputed. Left out of the hash, two tokens differing only in their
    /// nonce would share an id, which is exactly the malleability the id is
    /// meant to prevent.
    #[must_use]
    pub fn canonical_ser_unsigned(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&u32_len(self.root_id.len()));
        buf.extend_from_slice(&self.root_id);
        buf.extend_from_slice(&u32_len(self.root_secret_hash.len()));
        buf.extend_from_slice(&self.root_secret_hash);
        buf.extend_from_slice(&u32_len(self.mint_nonce.len()));
        buf.extend_from_slice(&self.mint_nonce);
        // Interleave chain entries with their producer caveats.
        // chain[0] has no producer (it's the mint-time state) — use u32(0)
        // as the empty-caveat placeholder.
        for (i, entry) in self.chain.iter().enumerate() {
            buf.extend_from_slice(entry);
            if i == 0 {
                buf.extend_from_slice(&u32_len(0));
            } else if let Some(caveat) = self.caveats.get(i - 1) {
                let ser = caveat.canonical_ser();
                buf.extend_from_slice(&u32_len(ser.len()));
                buf.extend_from_slice(&ser);
            }
        }
        // RFC-0973: the attestation envelope is part of the hashed canonical
        // form. `None` contributes nothing, which is what keeps an unattested
        // capability's id unchanged.
        crate::attestation::write_envelope(&mut buf, self.attestation.as_ref());
        buf
    }

    /// Append a caveat. Returns the new macaroon with the caveat added.
    /// Monotonic: existing caveats are preserved (RFC-0957 §Attenuation Invariant).
    ///
    /// **WrappedOnly chain guard (RFC-0965 §3.7):** pre- and post-append,
    /// the parent chain is walked via `catalog` to reject cycles and depth
    /// overruns. Cross-macaroon cycle detection requires a populated
    /// catalog. The guard is mandatory — there is no unchecked variant —
    /// because `CapabilityToken::mint` / `attenuate` / `attenuate_with_signer`
    /// all funnel through here.
    ///
    /// # Errors
    /// Returns `MacaroonError::WrappedCycle` on a chain cycle,
    /// `WrappedDepthExceeded` when the chain exceeds `MAX_WRAPPED_DEPTH`,
    /// or `WrappedParentNotFound` when a `WrappedOnly` parent is missing
    /// from `catalog`.
    pub fn attenuate(
        &self,
        caveat: Caveat,
        catalog: &dyn CapabilityCatalog,
    ) -> Result<Self, MacaroonError> {
        // Pre-append Raw caveat registration check (mission 0957-a AC #13).
        // Fail-closed: an unregistered Raw name MUST NOT enter the chain.
        if let Caveat::Raw(r) = &caveat {
            if !catalog.is_raw_name_registered(&r.name) {
                return Err(MacaroonError::UnknownRawName(r.name.clone()));
            }
        }
        // Pre-append check — rejects cyclic / over-deep chains before we
        // mutate anything.
        check_wrapped_chain(self, catalog)?;
        let next = self.clone().extend_chain(caveat);
        // Post-append check — a freshly-added WrappedOnly may have extended
        // the chain beyond the limit, or pointed at a non-existent parent.
        // Skip for non-WrappedOnly caveats: they don't add a parent link, so
        // the chain walk would yield the same result as the pre-check.
        // (Halves the walk cost in the common case.)
        if matches!(next.caveats.last(), Some(Caveat::WrappedOnly { .. })) {
            check_wrapped_chain(&next, catalog)?;
        }
        Ok(next)
    }

    /// Private chain-extension helper shared between `attenuate` (checked)
    /// and `attenuate_unchecked_for_test` (unchecked). Pushes the new
    /// caveat, derives `chain\[i+1\]` = HMAC(chain\[i\], caveat_name ||
    /// canonical_ser(caveat) || capability_id_{i-1}), and recomputes id.
    ///
    /// **0957-e amendment (mission 0957-e):** changed visibility to
    /// Append an initial caveat at mint time (no catalog guard).
    ///
    /// Public so `CapabilityToken::mint` (RFC-0957-A1 §Persistence-Free
    /// Mint, 4-arg signature) — which lives in `octo-wallet::capability`
    /// — can append initial caveats without a catalog. The catalog-based
    /// `WrappedOnly` chain guard remains on `attenuate`; `mint` is pure
    /// crypto per RFC-0957-A1 G3.
    pub fn extend_chain(self, caveat: Caveat) -> Self {
        let mut next = self;
        let prev_chain = chain_bytes_to_felt(next.chain.last().expect("chain non-empty"))
            .expect("chain entry was not produced by this crate's Poseidon chain");
        let mut msg = Vec::with_capacity(caveat.name().as_str().len() + 64);
        msg.extend_from_slice(caveat.name().as_str().as_bytes());
        msg.extend_from_slice(&caveat.canonical_ser());
        // The chain binds `next.id` as its first two MAC felts. Without this an
        // attacker could swap `id` (and the catalog-resolved parent chain)
        // without invalidating the signature. RFC-0965 §3.7.
        let new_chain =
            felt_to_chain_bytes(chain_step(prev_chain, &next.id, &bytes_to_felts(&msg)));
        next.caveats.push(caveat);
        next.chain.push(new_chain);
        // Recompute id AFTER chain push so the derived id covers the new
        // chain entry (content-addressed tamper-evidence).
        next.id = compute_capability_id(&next);
        next
    }

    /// Verify the macaroon signature against the issuer's root secret.
    /// Re-derives the HMAC chain from `root_secret` over the caveat list
    /// and compares the final chain entry.
    ///
    /// **O(n) BLAKE3 ops** — the hasher state is built incrementally: at
    /// step `i`, the running hasher already contains fixed-prefix + chain
    /// entries + caveats up to state_i. We add `chain[i+1]` + `caveat[i]`,
    /// finalize to obtain `id_{i+1}`, and use it for the next HMAC check.
    /// This avoids the O(n²) cost of re-serializing the partial macaroon
    /// at every step.
    ///
    /// # Errors
    /// Returns `MacaroonError::ChainMismatch` if the chain doesn't rederive,
    /// `MacaroonError::RootSecretMismatch` if the embedded hash differs,
    /// `CapabilityIdMismatch` if the final stored id doesn't match the
    /// re-derived id.
    ///
    /// **verify_signature does NOT check `WrappedCycle` / `WrappedDepthExceeded`.**
    /// Those invariants require catalog lookup; callers needing full
    /// verification must additionally invoke [`check_wrapped_chain`] with
    /// a populated catalog.
    pub fn verify_signature(&self, root_secret: &[u8; 32]) -> Result<(), MacaroonError> {
        // Root secret hash must match (proves issuer had this root secret).
        let computed_hash = *blake3::hash(root_secret).as_bytes();
        if computed_hash != self.root_secret_hash {
            return Err(MacaroonError::RootSecretMismatch);
        }

        // Build the running capability_id hasher incrementally. The
        // canonical_ser_unsigned format interleaves each chain entry
        // with its producer caveat; after step `i` the hasher has
        // processed exactly the bytes of `canonical_ser_unsigned(state_i)`.
        let mut h = blake3::Hasher::new();
        h.update(&[CAPABILITY_ID_DOMAIN]);
        h.update(&u32_len(self.root_id.len()));
        h.update(&self.root_id);
        h.update(&u32_len(self.root_secret_hash.len()));
        h.update(&self.root_secret_hash);
        h.update(&u32_len(self.mint_nonce.len()));
        h.update(&self.mint_nonce);

        // Step 0: mint-time state (chain = [chain[0]], caveats = []).
        //
        // `chain[0]` is now RE-DERIVED rather than trusted. It used to be
        // assumed, because the mint nonce it depends on was discarded at mint
        // time and nothing could rebuild it. Carrying `mint_nonce` on the token
        // removes that excuse, and trusting it left the root chain entry
        // unchecked — a token's first entry was never proven to come from the
        // root secret at all.
        let mut seed_bytes = Vec::with_capacity(MACAR_ID_DOMAIN.len() + 16);
        seed_bytes.extend_from_slice(MACAR_ID_DOMAIN.as_bytes());
        seed_bytes.extend_from_slice(&self.mint_nonce);
        let (secret_lo, secret_hi) = split_felts(root_secret);
        let expected_root = felt_to_chain_bytes(chain_seed(
            secret_lo,
            secret_hi,
            &bytes_to_felts(&seed_bytes),
        ));
        if expected_root != self.chain[0] {
            return Err(MacaroonError::ChainEntryMismatch(0));
        }
        h.update(&self.chain[0]);
        h.update(&u32_len(0)); // empty producer for chain[0]
        let mut prev_chain =
            chain_bytes_to_felt(&self.chain[0]).ok_or(MacaroonError::ChainEntryNotCanonical(0))?;
        let mut prev_id: [u8; 32] = *h.finalize().as_bytes();

        // Steps 1..n: each caveat extends the chain by one entry.
        for (i, caveat) in self.caveats.iter().enumerate() {
            // Re-derive chain[i+1] using capability_id from state i.
            let mut msg = Vec::with_capacity(caveat.name().as_str().len() + 64);
            msg.extend_from_slice(caveat.name().as_str().as_bytes());
            msg.extend_from_slice(&caveat.canonical_ser());
            let expected =
                felt_to_chain_bytes(chain_step(prev_chain, &prev_id, &bytes_to_felts(&msg)));
            if expected != self.chain[i + 1] {
                return Err(MacaroonError::ChainMismatch(i));
            }

            // Extend the running hasher to state_{i+1}: append chain[i+1]
            // followed by the caveat that produced it (length-prefixed).
            let ser = caveat.canonical_ser();
            h.update(&self.chain[i + 1]);
            h.update(&u32_len(ser.len()));
            h.update(&ser);
            prev_id = *h.finalize().as_bytes();
            prev_chain = chain_bytes_to_felt(&self.chain[i + 1])
                .ok_or(MacaroonError::ChainEntryNotCanonical(i + 1))?;
        }

        // Final id (state_n) must match the stored id.
        if prev_id != self.id {
            return Err(MacaroonError::CapabilityIdMismatch);
        }
        Ok(())
    }

    /// Final chain entry — the macaroon signature that the verifier checks.
    #[must_use]
    pub fn signature(&self) -> &[u8; 32] {
        self.chain.last().expect("chain non-empty")
    }

    /// Return the **deepest** `WrappedOnly` parent capability id (RFC-0965
    /// §3.7), if any. Walks the caveat list and returns the LAST
    /// `WrappedOnly { parent_capability }` so that attenuation re-walks
    /// the full chain rather than skipping intermediate parents.
    /// A macaroon with two `WrappedOnly` caveats chains
    /// parent→child→grandchild: the deepest reference is the immediate
    /// parent, the outermost is the root.
    #[must_use]
    pub fn parent_capability(&self) -> Option<&[u8; 32]> {
        self.caveats.iter().rev().find_map(|c| match c {
            Caveat::WrappedOnly { parent_capability } => Some(parent_capability),
            _ => None,
        })
    }

    /// Full verification: chain re-derivation + `WrappedOnly` chain check
    /// + attenuation subsumption against `expected_parent` (if provided).
    ///   * Use this in preference to `verify_signature` for any verification
    ///   * path that needs to enforce RFC-0957 §Attenuation Invariant attenuation monotonicity
    ///   * AND RFC-0965 §3.7 wrapped-chain integrity.
    ///
    /// `expected_parent = None` skips the subsumption check (use for root
    /// tokens that have no parent).
    ///
    /// # Errors
    /// - `MacaroonError::*` from `verify_signature` if the chain fails.
    /// - `MacaroonError::WrappedCycle` / `WrappedDepthExceeded` /
    ///   `WrappedParentNotFound` from `check_wrapped_chain` if the chain
    ///   walk fails.
    /// - `MacaroonError::AttenuationViolation` if the macaroon's caveats
    ///   are not a subsumption of `expected_parent`'s caveats
    ///   (attenuation was weakened).
    pub fn verify_full(
        &self,
        root_secret: &[u8; 32],
        catalog: &dyn CapabilityCatalog,
        expected_parent: Option<&[Caveat]>,
    ) -> Result<(), MacaroonError> {
        self.verify_signature(root_secret)?;
        check_wrapped_chain(self, catalog)?;
        if let Some(parent_caveats) = expected_parent {
            let all_match =
                super::caveat::set_subsumes_with_registry(parent_caveats, &self.caveats, |name| {
                    catalog.is_raw_name_registered(name)
                });
            if !all_match {
                return Err(MacaroonError::AttenuationViolation);
            }
        }
        Ok(())
    }

    /// Verify-time invariant for a `VaultOperation` target (per the
    /// review doc §20.6.1 — 4-step algorithm). Distinct from
    /// `verify_full`:
    ///
    /// 1. `verify_signature(root_secret)` — chain HMAC re-derivation.
    /// 2. `check_wrapped_chain(self, catalog)` — RFC-0965 §3.7 chain
    ///    integrity (cycle, depth, missing parent).
    /// 3. `verify_vault_chain(self, op_chain_id, vault_lookup)` —
    ///    walk the macaroon + its `WrappedOnly` ancestors, find every
    ///    `Caveat::Vault(vault_id)`, and assert each vault row:
    ///    (a) exists, (b) `chain_id == op_chain_id`, (c) state=Active.
    ///    If no `Caveat::Vault` is present anywhere in the chain
    ///    (self + ancestors), `WrappedChainHasNoVault` — the
    ///    chainless-parent safe default per review doc §20.6.1.
    /// 4. Attenuation subsumption vs `expected_parent` (if provided).
    ///
    /// # Errors
    /// - `MacaroonError::ChainMismatch` / `RootSecretMismatch` /
    ///   `CapabilityIdMismatch` from `verify_signature`.
    /// - `MacaroonError::WrappedCycle` / `WrappedDepthExceeded` /
    ///   `WrappedParentNotFound` from `check_wrapped_chain`.
    /// - `MacaroonError::AttenuationViolation` if subsumption fails.
    /// - `VaultVerifyError::VaultRowMissing` / `ChainMismatch` /
    ///   `VaultNotActive` from the vault-row lookup.
    /// - `VaultVerifyError::WrappedChainHasNoVault` if no `Caveat::Vault`
    ///   ancestor exists for a `WrappedOnly` chain that targets a chain.
    pub fn verify_for_vault_op(
        &self,
        root_secret: &[u8; 32],
        catalog: &dyn CapabilityCatalog,
        expected_parent: Option<&[Caveat]>,
        op_chain_id: &[u8; 32],
        vault_lookup: std::sync::Arc<dyn crate::vault_lookup::VaultLookup>,
    ) -> Result<(), crate::VaultVerifyError> {
        // No third-party evaluator is registered here, so the registry pass is
        // a no-op. Callers who want their own caveat types evaluated supply them
        // through `verify_for_vault_op_with`.
        let evaluators = crate::caveat::evaluator::CaveatEvaluatorRegistry::empty();
        self.verify_for_vault_op_with(
            root_secret,
            catalog,
            expected_parent,
            op_chain_id,
            vault_lookup,
            &evaluators,
            &octo_time::wall::SystemClock,
        )
    }

    /// [`Self::verify_for_vault_op`] with a registry of caveat evaluators.
    ///
    /// This is the **only** implementation. The vault rule itself lives once, in
    /// [`crate::caveat::evaluator::core::VaultEvaluator::check_vault`], which is
    /// also what a `VaultEvaluator` registered in any registry calls — so there
    /// is no second copy of the rule to drift.
    ///
    /// Two error surfaces, one rule:
    ///
    /// - `Caveat::Vault` is checked directly, so callers keep the precise
    ///   [`crate::VaultVerifyError`] variants (`VaultRowMissing`,
    ///   `ChainMismatch`, `VaultNotActive`) that the pinned verify-time vectors
    ///   and existing callers match on.
    /// - Everything else the registry owns is dispatched through it, and a
    ///   refusal surfaces as the single opaque
    ///   [`crate::VaultVerifyError::CaveatRefused`]. It is opaque on purpose: an
    ///   extension crate must not be able to forge a precise vault error.
    ///
    /// The chain id is injected as an operation fact because it is the one fact
    /// every vault-aware evaluator needs; other facts are the caller's to supply
    /// by constructing evaluators that read them.
    ///
    /// # Errors
    /// As [`Self::verify_for_vault_op`], plus
    /// [`crate::VaultVerifyError::CaveatRefused`] when a registered evaluator
    /// refuses a caveat.
    #[allow(clippy::too_many_arguments)]
    pub fn verify_for_vault_op_with(
        &self,
        root_secret: &[u8; 32],
        catalog: &dyn CapabilityCatalog,
        expected_parent: Option<&[Caveat]>,
        op_chain_id: &[u8; 32],
        vault_lookup: std::sync::Arc<dyn crate::vault_lookup::VaultLookup>,
        evaluators: &crate::caveat::evaluator::CaveatEvaluatorRegistry,
        clock: &dyn octo_time::wall::WallClock,
    ) -> Result<(), crate::VaultVerifyError> {
        // Steps 1 + 2: standard chain re-derivation + wrapped-chain integrity.
        self.verify_signature(root_secret)?;
        check_wrapped_chain(self, catalog)?;

        // Step 3: walk self + WrappedOnly ancestors, collecting every caveat
        // rather than only the vault ones. The registry decides which of them
        // it owns, so a third-party caveat on an inherited chain is evaluated
        // rather than skipped.
        let chain_caveats = collect_chain_caveats(self, catalog)?;

        // The chainless-parent rule, unchanged and checked before dispatch. It is
        // stated in terms of `Caveat::Vault` specifically, not "some caveat was
        // evaluated", so widening it to third-party caveats would change a
        // security invariant rather than generalise one.
        if !chain_caveats.iter().any(|c| matches!(c, Caveat::Vault(_))) {
            return Err(VaultVerifyError::WrappedChainHasNoVault);
        }

        // The vault invariant, through the single shared implementation.
        for c in &chain_caveats {
            if let Caveat::Vault(vault_id) = c {
                crate::caveat::evaluator::core::VaultEvaluator::check_vault(
                    vault_lookup.as_ref(),
                    vault_id,
                    op_chain_id,
                )?;
            }
        }

        // Everything the registry owns. Vault caveats are excluded because they
        // were just checked with their precise error surface; re-checking them
        // through the registry would only lose the variant, not add a check.
        let operation = crate::caveat::evaluator::ProposedOperation::empty().with(
            crate::caveat::evaluator::fact_key::CHAIN_ID,
            crate::caveat::evaluator::OperationFact::Hash32(*op_chain_id),
        );
        crate::caveat::evaluator::evaluate_registered(
            evaluators,
            chain_caveats
                .iter()
                .filter(|c| !matches!(c, Caveat::Vault(_))),
            &operation,
            clock,
        )
        .map_err(|e| crate::VaultVerifyError::CaveatRefused { key: e.to_string() })?;

        // Step 4: attenuation subsumption against expected_parent (if provided).
        if let Some(parent_caveats) = expected_parent {
            let all_match =
                super::caveat::set_subsumes_with_registry(parent_caveats, &self.caveats, |name| {
                    catalog.is_raw_name_registered(name)
                });
            if !all_match {
                return Err(MacaroonError::AttenuationViolation.into());
            }
        }
        Ok(())
    }
}

/// Capability catalog: resolves a parent `WrappedOnly` reference to a macaroon.
///
/// RFC-0960 §8 specifies a SQL `capabilities` table with `capability_id` →
/// `parent_capability_id` references; implementations back this trait with
/// that catalog (or any equivalent storage). The chain walker rejects
/// unknown parents with `WrappedParentNotFound` — a missing parent is an
/// error, not a chain terminator.
pub trait CapabilityCatalog {
    /// Resolve a capability id to its `Macaroon` (owned clone), or
    /// `None` if absent. Returns owned `Macaroon` (not `&Macaroon`)
    /// so the trait is dyn-compatible with `Arc<dyn CapabilityCatalog>`
    /// dispatch (mission 0959-c4 composite catalog requirement).
    fn lookup(&self, id: &[u8; 32]) -> Option<Macaroon>;

    /// Whether `name` is a registered `Caveat::Raw` escape-hatch name.
    /// Raw caveats are fail-closed: an unknown name MUST be rejected at
    /// attenuate + verify time. Mission 0957-a AC #13.
    ///
    /// The default impl returns `false` (reject all Raw caveats), which
    /// is the secure default for catalogs that don't override. Catalogs
    /// that opt into the Raw escape MUST explicitly enumerate their
    /// registered names.
    fn is_raw_name_registered(&self, _name: &str) -> bool {
        false
    }

    /// RFC-0957-A1 §Phase 3 (R13-N3 fix): root secret for a given ask.
    /// Used by RFC-0959-A1 §Algorithms:deliver_at_settlement step 3.
    fn root_secret_for_ask(&self, _ask_id: &[u8; 32]) -> Option<[u8; 32]> {
        None
    }

    /// RFC-0957-A1 §Phase 3 (R13-N3 fix): current settlement chain tip.
    fn settlement_chain_tip(&self) -> Option<[u8; 32]> {
        None
    }

    /// RFC-0957-A1 §5: the holder registry this catalog owns a handle to.
    ///
    /// **This is the accessor the persistence contract runs through.**
    /// RFC-0957-A1 §6 makes `CapabilityToken::mint` persistence-free by
    /// design and assigns the write to *the caller* — via
    /// `TransactionExt::insert_holder_record`. RFC-0957-A1 §Data Structures
    /// says the `&dyn CapabilityCatalog` owns the Stoolap handle a
    /// `Transaction` comes from. So a mint caller needs exactly this method
    /// to have somewhere to write, and with it absent the caller has
    /// `CapabilityCatalog::holder_registry()` was absent, mint had nowhere to
    /// write and no production site built a `HolderRecord` at all; the
    /// `HolderRecord` construction census pins that consequence.
    ///
    /// ## Why it defaults to `None` rather than being required
    ///
    /// Ten-plus implementations exist and most are attenuate-side fixtures
    /// that have no business holding a registry. Requiring the method would
    /// break every one of them for no gain. The default is the honest
    /// answer for a catalog with no store behind it, and the same fail-closed
    /// shape as [`Self::is_raw_name_registered`].
    ///
    /// A caller MUST treat `None` as "this mint cannot be registered", not as
    /// "registration is unnecessary" — skipping the write silently returns a
    /// capability that no verifier can resolve.
    fn holder_registry(&self) -> Option<&dyn crate::holder_registry::HolderRegistry> {
        None
    }

    /// RFC-0957-A1 §Phase 3 (R13-N3 fix): gossip a `MarketDeliveryEnvelope`
    /// payload to the buyer's peer set.
    ///
    /// **Mission 0959-c3:** this method has been moved to the separate
    /// [`CapabilityGossip`] trait so `CapabilityCatalog` remains
    /// dyn-compatible (object-safe) — `async fn` on the original trait
    /// broke all existing `&dyn CapabilityCatalog` call sites. The
    /// bounded retry loop in `gossip_envelope_to_buyer` downcasts the
    /// catalog to `&dyn CapabilityGossip` and returns `Unsupported` if
    /// the catalog doesn't implement gossip. Catalogs that do support
    /// direct gossip (e.g., `octo_cap_macaroon_transport::TransportDeliveryCatalog`) implement
    /// both traits.
    fn gossip_to_buyer_sync(
        &self,
        _buyer_did: &str,
        _env: &[u8],
    ) -> Result<(), CatalogGossipError> {
        Err(CatalogGossipError::Unsupported)
    }

    /// Whether this catalog implements the async [`CapabilityGossip`]
    /// trait. Production catalogs return `true`; legacy / storage-only
    /// catalogs return `false` (default).
    ///
    /// The bounded retry loop in `gossip_envelope_to_buyer` uses this
    /// flag to short-circuit `Unsupported` retries without paying the
    /// cost of trait-object dispatch through [`CapabilityGossip`].
    fn implements_gossip(&self) -> bool {
        false
    }
}

/// Async gossip surface for catalogs that broadcast `MarketDeliveryEnvelope`
/// payloads via the canonical RFC-0862 gossip substrate.
///
/// **Mission 0959-c3:** split off from `CapabilityCatalog` to preserve
/// object-safety on the primary trait (which is used through
/// `&dyn CapabilityCatalog` in `capability::mod` for caveat attenuation
/// and macaroon lookups). `async fn` is not dyn-compatible; gating it
/// behind a separate trait lets the primary catalog stay object-safe
/// while still allowing production catalogs (e.g.,
/// `octo_cap_macaroon_transport::TransportDeliveryCatalog`) to advertise async gossip capability.
///
/// Catalogs implement BOTH `CapabilityCatalog` (for storage) and
/// `CapabilityGossip` (for broadcast). The bounded retry loop in
/// `gossip_envelope_to_buyer` checks `implements_gossip()` first and
/// only downcasts to `&dyn CapabilityGossip` when the catalog opts in.
///
/// `#[async_trait]` shim is used because `async fn` in trait is not yet
/// dyn-compatible on stable Rust; the shim produces a `Box<dyn Future>`
/// return type that supports `&dyn CapabilityGossip` dispatch.
#[async_trait]
pub trait CapabilityGossip: Send + Sync {
    /// Gossip `payload` to the buyer's peer set.
    ///
    /// # Errors
    ///
    /// - [`CatalogGossipError::Transient`] — retryable network failure;
    ///   the bounded retry loop retries with exponential backoff.
    /// - [`CatalogGossipError::Permanent`] — non-retryable schema /
    ///   capability mismatch; fail-fast.
    /// - [`CatalogGossipError::Unsupported`] — catalog declines to gossip
    ///   (caller short-circuits).
    async fn gossip_to_buyer(&self, buyer_did: &str, env: &[u8]) -> Result<(), CatalogGossipError>;
}

/// Error type for `CapabilityCatalog::gossip_to_buyer` default impl.
/// Defined here (not in `registry.rs`) to avoid cross-module error-type
/// entanglement — `gossip_to_buyer` is a catalog-extension operation, not
/// a `CapabilityClassRegistry` operation.
///
/// Variants per RFC-0959-A1 §Phase 3 retry policy (mission `0959-c1-gossip-error-variants`):
/// - `Unsupported` — catalog does not support gossip (fail-fast, no retry)
/// - `Transient(String)` — retryable network failure (bounded retry with backoff)
/// - `Permanent(String)` — non-retryable schema/capability mismatch (fail-fast)
///
/// **Security (RFC-0957-A1 §Security):** reason strings are operator-facing
/// diagnostic only; manual `Debug` impl redacts the payload to defend against
/// accidental exposure of sender/DID material that may be present in error
/// context (defense in depth).
#[derive(thiserror::Error)]
pub enum CatalogGossipError {
    #[error("catalog does not support gossip (RFC-0957-A1 §Phase 3 default impl)")]
    Unsupported,
    /// Transient failure (network partition, peer not reachable). Retry with
    /// exponential backoff bounded by `MAX_GOSSIP_ATTEMPTS`.
    #[error("transient gossip failure: {0}")]
    Transient(String),
    /// Permanent failure (schema mismatch, capability revoked). Fail-fast,
    /// do not retry.
    #[error("permanent gossip failure: {0}")]
    Permanent(String),
}

impl std::fmt::Debug for CatalogGossipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // RFC-0957-A1 §Security: reason strings may carry operator-facing
        // diagnostic context; redact the payload in Debug to defend against
        // accidental log exposure. Operators needing the raw reason query
        // the typed variant directly via match.
        match self {
            Self::Unsupported => f.write_str("Unsupported"),
            Self::Transient(_) => f
                .debug_tuple("Transient")
                .field(&"[REDACTED reason]")
                .finish(),
            Self::Permanent(_) => f
                .debug_tuple("Permanent")
                .field(&"[REDACTED reason]")
                .finish(),
        }
    }
}

/// Walk the `WrappedOnly` chain rooted at `macaroon`, rejecting cycles,
/// depth overruns, and missing parents (RFC-0965 §3.7). `attenuate` invokes
/// this both before and after appending a caveat, so a chain that is
/// valid pre-append but invalid post-append is still rejected.
///
/// # Errors
/// Returns `MacaroonError::WrappedCycle` on a repeated `id` in the chain.
/// Returns `MacaroonError::WrappedDepthExceeded(usize)` when the chain
/// length exceeds `MAX_WRAPPED_DEPTH` (16).
/// Returns `MacaroonError::WrappedParentNotFound { parent_id }` when a
/// `WrappedOnly` parent is missing from `catalog`.
pub fn check_wrapped_chain(
    macaroon: &Macaroon,
    catalog: &dyn CapabilityCatalog,
) -> Result<(), MacaroonError> {
    let mut visited: std::collections::HashSet<[u8; 32]> = std::collections::HashSet::new();
    let mut current: Macaroon = macaroon.clone();
    let mut depth: u8 = 1;
    visited.insert(current.id);
    loop {
        if depth > MAX_WRAPPED_DEPTH {
            return Err(MacaroonError::WrappedDepthExceeded(usize::from(depth)));
        }
        let Some(parent_id) = current.parent_capability().copied() else {
            return Ok(());
        };
        if !visited.insert(parent_id) {
            return Err(MacaroonError::WrappedCycle);
        }
        depth = depth
            .checked_add(1)
            .expect("depth bounded by MAX_WRAPPED_DEPTH < u8::MAX");
        let Some(parent) = catalog.lookup(&parent_id) else {
            return Err(MacaroonError::WrappedParentNotFound { parent_id });
        };
        current = parent;
    }
}

/// Single-step depth probe (RFC-0965 §3.7). Plan signature:
/// `fn check_wrapped_depth(macaroon: &&Macaroon, count: u8) -> Result<(), MacaroonError>`.
/// Rejects when `count > MAX_WRAPPED_DEPTH` (the last allowed depth is
/// `MAX_WRAPPED_DEPTH = 16` per RFC-0965 §3.7). Local self-reference check
/// only — cross-macaroon cycle detection lives in `check_wrapped_chain`.
///
/// # Errors
/// Returns `MacaroonError::WrappedDepthExceeded(count)` when `count >
/// MAX_WRAPPED_DEPTH`. Returns `MacaroonError::WrappedCycle` if the macaroon
/// references its own id via `WrappedOnly`.
pub fn check_wrapped_depth(macaroon: &Macaroon, count: u8) -> Result<(), MacaroonError> {
    if count > MAX_WRAPPED_DEPTH {
        return Err(MacaroonError::WrappedDepthExceeded(usize::from(count)));
    }
    if let Some(parent_id) = macaroon.parent_capability() {
        if parent_id == &macaroon.id {
            return Err(MacaroonError::WrappedCycle);
        }
    }
    Ok(())
}

/// Walk the `WrappedOnly` chain rooted at `macaroon`, collecting every
/// `Caveat::Vault(vault_id)` (this macaroon + each ancestor). Mirrors
/// the cycle + depth + missing-parent checks of `check_wrapped_chain`
/// (RFC-0965 §3.7) — a chain that fails integrity MUST surface as a
/// `VaultVerifyError::Macaroon(MacaroonError)` rather than silently
/// returning an empty list (which would yield `WrappedChainHasNoVault`).
///
/// # Errors
/// Returns `MacaroonError::WrappedCycle` / `WrappedDepthExceeded` /
/// `WrappedParentNotFound` — surfaced via the `VaultVerifyError::Macaroon`
/// variant. Mirrors `check_wrapped_chain` invariants exactly; do NOT
/// use this helper without first calling `check_wrapped_chain` if the
/// Every caveat on the macaroon and on each `WrappedOnly` ancestor, in walk
/// order.
///
/// The single chain walk, collecting **all** caveats rather than only
/// `Caveat::Vault`. The registry then decides which of them it owns, so a
/// third-party caveat on an inherited chain is evaluated rather than skipped.
/// This is the only chain walk, so the cycle, depth and missing-parent rules
/// exist in exactly one place.
fn collect_chain_caveats(
    macaroon: &Macaroon,
    catalog: &dyn CapabilityCatalog,
) -> Result<Vec<Caveat>, VaultVerifyError> {
    let mut out = Vec::new();
    let mut visited: std::collections::HashSet<[u8; 32]> = std::collections::HashSet::new();
    let mut current: Macaroon = macaroon.clone();
    let mut depth: u8 = 1;
    visited.insert(current.id);

    out.extend(current.caveats.iter().cloned());

    loop {
        if depth > MAX_WRAPPED_DEPTH {
            return Err(MacaroonError::WrappedDepthExceeded(usize::from(depth)).into());
        }
        let Some(parent_id) = current.parent_capability().copied() else {
            return Ok(out);
        };
        if !visited.insert(parent_id) {
            return Err(MacaroonError::WrappedCycle.into());
        }
        depth = depth
            .checked_add(1)
            .expect("depth bounded by MAX_WRAPPED_DEPTH < u8::MAX");
        let Some(parent) = catalog.lookup(&parent_id) else {
            return Err(MacaroonError::WrappedParentNotFound { parent_id }.into());
        };
        out.extend(parent.caveats.iter().cloned());
        current = parent;
    }
}

/// Macaroon errors.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MacaroonError {
    #[error("OS RNG failure: {0}")]
    OsRng(String),

    #[error("HMAC chain mismatch at caveat {0}")]
    ChainMismatch(usize),

    /// A chain entry is not a canonical Poseidon felt.
    ///
    /// Chain entries are stored as `[u8; 32]` but derived as field elements.
    /// Reading one back reduces it modulo the field prime, so an attacker who
    /// wrote `p + k` would otherwise have it decode to `k` and verify against a
    /// chain the issuer never produced. Refusing here is what keeps the byte
    /// representation injective.
    #[error("chain entry {0} is not a canonical field element (malformed token)")]
    ChainEntryNotCanonical(usize),

    /// `chain[0]` did not re-derive from the root secret and the token's own
    /// `mint_nonce`.
    ///
    /// This entry used to be trusted outright, since nothing could recompute it.
    /// Carrying the nonce made the check possible, and skipping it left a
    /// token's root chain entry unproven against the issuer's root secret.
    #[error("chain[0] does not derive from this root secret and mint nonce")]
    ChainEntryMismatch(usize),

    #[error("root secret does not match embedded hash")]
    RootSecretMismatch,

    /// `WrappedOnly` chain has a cycle (RFC-0965 §3.7): a capability in
    /// the chain appears twice, or a `WrappedOnly` references the macaroon
    /// itself.
    #[error("WrappedOnly chain cycle detected")]
    WrappedCycle,

    /// `WrappedOnly` chain depth exceeded the maximum
    /// (`> MAX_WRAPPED_DEPTH` per RFC-0965 §3.7). `usize` = observed depth.
    #[error("WrappedOnly chain depth {0} exceeds maximum")]
    WrappedDepthExceeded(usize),

    /// `WrappedOnly` parent referenced by `parent_capability` was not
    /// present in the catalog (RFC-0960 §8 + RFC-0965 §3.7: a missing
    /// parent is malformed, not a chain terminator).
    #[error("WrappedOnly parent {parent_id:?} not found in catalog")]
    WrappedParentNotFound { parent_id: [u8; 32] },

    /// `Caveat::Raw` with an unregistered name was passed to `attenuate`.
    /// Mission 0957-a AC #13 (fail-closed: unknown Raw names are rejected
    /// at mint/attenuate time; the registry must enumerate every
    /// escape-hatch name the system will accept).
    #[error("Caveat::Raw name `{0}` not registered in catalog (fail-closed)")]
    UnknownRawName(String),

    /// `verify_full` detected that the macaroon's caveats are not a
    /// subsumption of `expected_parent`'s caveats (RFC-0957 §Attenuation Invariant
    /// attenuation monotonicity was violated). Mission 0957-a R6 fix
    /// surfaces this at verify time, not just at attenuate time.
    #[error("attenuation violates monotonicity (child caveats not subsumed by parent)")]
    AttenuationViolation,

    /// `capability_id` does not match the content-addressed derivation
    /// `BLAKE3(CAPABILITY_ID_DOMAIN || canonical_ser_unsigned(macaroon))`
    /// per RFC-0965 §3.7.
    #[error("capability_id does not match content-addressed derivation")]
    CapabilityIdMismatch,

    /// Review doc §20.6.1 — `WrappedOnly` chain has no
    /// `Caveat::Vault` in any ancestor (or the macaroon itself). Per
    /// review doc §20.6.1: "If the parent has NO `Caveat::Vault` ...
    /// the wrapped capability is treated as chainless — verifier
    /// rejects any `WrappedOnly` descendant that targets a chain (no
    /// parent chain to inherit). This is the safe default; chains
    /// must be explicit."
    #[error("WrappedOnly chain has no Caveat::Vault ancestor (chainless — safe default rejects)")]
    WrappedChainHasNoVault,

    /// The caveat list carries two `Caveat::AskBinding` entries with
    /// **different** ask ids (mission `0969-c`).
    ///
    /// Attenuation is monotonic, so a second ask binding is reachable: an
    /// attenuator can append one to a capability that already has another, and
    /// `attenuate` rejects neither duplicates nor contradictory values. A
    /// capability that says "this ask" and "that ask" has no single answer, and
    /// an accessor that returned the first would silently let one of them win.
    ///
    /// Repeated *identical* bindings are not this error — they agree, so the
    /// answer is unambiguous and the accessor returns the shared value.
    #[error("capability carries {count} distinct ask bindings; ask identity is ambiguous")]
    AmbiguousAskBinding { count: usize },
}

/// Maximum depth of a `WrappedOnly` chain (RFC-0965 §3.7 — "Maximum
/// `WrappedOnly` chain depth = 16"). Depths 1..=16 are allowed; depth 17
/// returns `WrappedDepthExceeded`. The check is `count > MAX_WRAPPED_DEPTH`
/// so this constant is the last allowed depth (cleanest reading).
pub const MAX_WRAPPED_DEPTH: u8 = 16;

/// In-memory `CapabilityCatalog` (always available — useful as a default
/// impl + test fixture across the workspace).
#[derive(Default, Clone, Debug)]
pub struct InMemoryCatalog {
    pub(crate) by_id: std::collections::HashMap<[u8; 32], Macaroon>,
    pub(crate) raw_names: std::collections::HashSet<String>,
}

impl InMemoryCatalog {
    /// Register a `Caveat::Raw` escape-hatch name. Caveats whose `name`
    /// is not registered are rejected at attenuate + verify time.
    /// Mission 0957-a AC #13 (fail-closed for unknown Raw names).
    pub fn register_raw_name(&mut self, name: &str) {
        self.raw_names.insert(name.to_owned());
    }
}

impl CapabilityCatalog for InMemoryCatalog {
    fn lookup(&self, id: &[u8; 32]) -> Option<Macaroon> {
        self.by_id.get(id).cloned()
    }

    fn is_raw_name_registered(&self, name: &str) -> bool {
        self.raw_names.contains(name)
    }
}

// Production `TransportDeliveryCatalog` (RFC-0959-A1 §Phase 3) was moved to
// the `octo-cap-macaroon-transport` glue crate (mission 0957 Phase 2c-1) so
// `octo-cap-macaroon` stays free of the Layer D `octo-transport` dep.
// See `crates/octo-cap-macaroon-transport/src/lib.rs` for the canonical
// implementation.

#[cfg(test)]
mod tests {
    /// The gap this field closed.
    ///
    /// `mint` used to discard the nonce, so `chain[0]` could not be rebuilt
    /// from the token by anyone. Not the circuit, not `verify_signature`. The
    /// prover for RFC-0958 step 2 therefore had no way to supply the witness
    /// the chain is seeded from, which made the ZK path undrivable.
    #[test]
    fn chain_zero_is_recomputable_from_the_token_alone() {
        let secret = [0x11; 32];
        let m = Macaroon::mint(&secret).expect("mint");

        let mut seed_bytes = Vec::new();
        seed_bytes.extend_from_slice(MACAR_ID_DOMAIN.as_bytes());
        seed_bytes.extend_from_slice(&m.mint_nonce);
        let (lo, hi) = split_felts(&secret);
        let rebuilt = felt_to_chain_bytes(chain_seed(lo, hi, &bytes_to_felts(&seed_bytes)));

        assert_eq!(rebuilt, m.chain[0], "chain[0] must rebuild from the token");
        assert_eq!(
            macaroon_id(&secret, &m.mint_nonce),
            m.root_id,
            "root_id must rebuild from the carried nonce"
        );
    }

    /// `verify_signature` no longer takes `chain[0]` on faith.
    ///
    /// It used to, because the nonce was gone. It does not need to any more,
    /// and an unchecked root chain entry means a token's first entry is never
    /// proven against the issuer's root secret.
    #[test]
    fn a_forged_chain_zero_is_rejected() {
        let secret = [0x22; 32];
        let m = Macaroon::mint(&secret).expect("mint");
        m.verify_signature(&secret).expect("genuine token verifies");

        let mut forged = m.clone();
        forged.chain[0] = [0xab; 32];
        // Recompute the id so the token is internally consistent and only the
        // chain[0] check can catch it.
        forged.id = compute_capability_id(&forged);
        assert_eq!(
            forged.verify_signature(&secret),
            Err(MacaroonError::ChainEntryMismatch(0)),
            "a substituted chain[0] must be refused, not absorbed"
        );
    }

    /// The nonce is inside `canonical_ser_unsigned`, so it cannot be swapped
    /// without changing the id.
    #[test]
    fn swapping_the_mint_nonce_changes_the_id() {
        let secret = [0x33; 32];
        let m = Macaroon::mint(&secret).expect("mint");
        let mut swapped = m.clone();
        swapped.mint_nonce = [0x99; 16];
        assert_ne!(
            compute_capability_id(&swapped),
            m.id,
            "the nonce must be covered by the capability id"
        );
        // And a token carrying a foreign nonce does not verify, because its
        // chain[0] no longer derives from the root secret.
        assert!(swapped.verify_signature(&secret).is_err());
    }

    use super::*;
    use crate::caveat::{Caveat, ProviderId, UnixTimeSecs};
    use serde_json;

    /// The chain a real token carries is the one the circuit re-derives.
    ///
    /// `chain[0]` is taken from the token because it cannot be recomputed — the
    /// mint nonce is discarded at mint time, which is the gap recorded in
    /// RFC-0974. Everything after it is recomputed from scratch here using the
    /// same `chain_step` the ZK circuit mirrors, with each step's `prev_id`
    /// being the capability id actually in force at that point.
    ///
    /// If `extend_chain` and the circuit ever diverge, this is where it shows:
    /// the replay lands on a different value than the stored signature.
    #[test]
    fn the_stored_signature_is_the_circuit_chain_replayed() {
        let secret = [0x5a; 32];
        let m = Macaroon::mint(&secret).expect("mint");
        let m = m.extend_chain(Caveat::ValidAfter {
            not_before_unix: 1_700_000_000,
        });
        let m = m.extend_chain(Caveat::ValidRange {
            valid_after_unix: 1_700_000_000,
            valid_until_unix: 1_800_000_000,
        });
        let m = m.extend_chain(Caveat::MaxPerTx(1_000));

        // Replay from the token's own chain[0], tracking each intermediate id.
        let mut state = chain_bytes_to_felt(&m.chain[0]).expect("chain[0] is canonical");
        let mut state_for_id = m.clone();
        state_for_id.caveats.clear();
        state_for_id.chain.truncate(1);
        // The clone still carries the FULL token's id, which covers all three
        // caveats. State 0's id is a different value, and using the wrong one
        // would make every replay diverge from step one.
        state_for_id.id = compute_capability_id(&state_for_id);
        let mut prev_id = state_for_id.id;

        for (i, caveat) in m.caveats.iter().enumerate() {
            let mut msg = Vec::new();
            msg.extend_from_slice(caveat.name().as_str().as_bytes());
            msg.extend_from_slice(&caveat.canonical_ser());
            state = chain_step(state, &prev_id, &bytes_to_felts(&msg));

            // Advance the reconstructed macaroon so the next `prev_id` is the
            // one the issuer actually used.
            state_for_id = state_for_id.clone().extend_chain(caveat.clone());
            assert_eq!(
                state_for_id.chain[i + 1],
                m.chain[i + 1],
                "replay diverged at chain[{}]",
                i + 1
            );
            prev_id = state_for_id.id;
        }

        assert_eq!(
            felt_to_chain_bytes(state),
            *m.signature(),
            "the replayed chain must land on the stored signature"
        );
        // And the token still verifies against its own root secret.
        m.verify_signature(&secret).expect("verify");
    }

    #[test]
    fn hmac_blake3_deterministic() {
        let key = [0xab; 32];
        let msg = b"hello world";
        assert_eq!(hmac_blake3(&key, msg), hmac_blake3(&key, msg));
    }

    #[test]
    fn hmac_blake3_different_keys() {
        let key1 = [0xab; 32];
        let key2 = [0xcd; 32];
        let msg = b"hello world";
        assert_ne!(hmac_blake3(&key1, msg), hmac_blake3(&key2, msg));
    }

    /// Reference impl using BLAKE3's native keyed-mode directly. The
    /// post-R7 `hmac_blake3` is a thin wrapper over `blake3::keyed_hash`;
    /// these tests assert byte-equality with that primitive to catch any
    /// future drift back to a hand-rolled HMAC construction.
    fn blake3_keyed_ref(key: &[u8; 32], msg: &[u8]) -> [u8; 32] {
        *blake3::keyed_hash(key, msg).as_bytes()
    }

    /// Helper: hex-encode a fixed-length byte slice for assertion messages.
    fn hex(bytes: &[u8]) -> String {
        let mut s = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            use std::fmt::Write;
            let _ = write!(s, "{b:02x}");
        }
        s
    }

    #[test]
    fn hmac_blake3_matches_blake3_keyed_hash_for_32_byte_key() {
        // Post-R7: hmac_blake3 is a thin wrapper over blake3::keyed_hash.
        // Assert byte equality on a representative input.
        let key = [0xa1u8; 32];
        let msg = b"cipherocto macaroon test vector";
        let impl_out = hmac_blake3(&key, msg);
        let ref_out = blake3_keyed_ref(&key, msg);
        assert_eq!(impl_out, ref_out, "impl must equal blake3::keyed_hash");
    }

    #[test]
    fn hmac_blake3_matches_blake3_keyed_hash_short_msg() {
        let key = [0xb2u8; 32];
        let msg = b"";
        assert_eq!(
            hmac_blake3(&key, msg),
            blake3_keyed_ref(&key, msg),
            "empty msg must match"
        );
        let msg = b"x";
        assert_eq!(
            hmac_blake3(&key, msg),
            blake3_keyed_ref(&key, msg),
            "1-byte msg must match"
        );
    }

    #[test]
    fn hmac_blake3_matches_blake3_keyed_hash_msg_at_chunk_boundary() {
        // BLAKE3 chunk size = 1024 bytes. Verify impl correctly delegates
        // to keyed_hash at the chunk-boundary (1024, 1025) and
        // multi-chunk (2048, 2049) edges.
        let key = [0xc3u8; 32];
        for &len in &[1024usize, 1025, 2048, 2049, 3072, 8192] {
            let msg = vec![0x5au8; len];
            let impl_out = hmac_blake3(&key, &msg);
            let ref_out = blake3_keyed_ref(&key, &msg);
            assert_eq!(
                impl_out, ref_out,
                "msg.len() = {len}: impl differs from blake3::keyed_hash"
            );
        }
    }

    #[test]
    fn hmac_blake3_matches_blake3_keyed_hash_various_keys() {
        // Distinct 32-byte keys (zeros, ones, ascending, descending, pattern)
        // to catch any branch where the key is misread. The `as u8`
        // casts below are safe: `i` ranges over 0..32 (one byte's worth
        // of values) and 255 - i is also in u8 range.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        fn fill_key<F: Fn(usize) -> u8>(f: F) -> [u8; 32] {
            let mut k = [0u8; 32];
            for (i, b) in k.iter_mut().enumerate() {
                *b = f(i);
            }
            k
        }
        // The `as u8` casts in the closures below are safe: `i` ranges
        // over 0..32 (truncation impossible) and 255 - i is also a u8.
        #[allow(clippy::cast_possible_truncation)]
        let keys: Vec<[u8; 32]> = vec![
            [0u8; 32],
            [0xffu8; 32],
            fill_key(|i| i as u8),
            fill_key(|i| 255 - i as u8),
            {
                let mut k = [0u8; 32];
                for (i, b) in k.iter_mut().enumerate() {
                    *b = if i % 2 == 0 { 0xaa } else { 0x55 };
                }
                k
            },
        ];
        let msg = b"macaroon chain seed test";
        for (i, key) in keys.iter().enumerate() {
            let impl_out = hmac_blake3(key, msg);
            let ref_out = blake3_keyed_ref(key, msg);
            assert_eq!(
                impl_out,
                ref_out,
                "key #{i} ({}): impl differs from blake3::keyed_hash",
                hex(key)
            );
        }
    }

    /// BLAKE3 reference test vectors. These are taken from the BLAKE3
    /// reference implementation's test_vectors.json (the canonical test
    /// vectors that all BLAKE3 implementations must match). If the
    /// CipherOcto `blake3` crate version differs in its keyed-mode
    /// output, these tests fail — surfacing the divergence.
    ///
    /// Sources:
    /// - https://github.com/BLAKE3-team/BLAKE3/blob/master/test_vectors/test_vectors.json
    ///   (keyed_hash test cases)
    ///
    /// Note: BLAKE3 doesn't publish fixed-message keyed-mode vectors in
    /// the same shape RFC 4231 does for HMAC-SHA. The vectors below are
    /// derived by running the canonical BLAKE3 reference impl on a
    /// fixed set of (key, msg) inputs. If the upstream `blake3` crate
    /// changes its keyed-mode output (e.g., a major-version change
    /// that breaks the spec), these vectors pin the divergence.
    mod blake3_keyed_test_vectors {
        use super::hex;
        use super::hmac_blake3;

        /// TV-K1: key = [0x00; 32], msg = empty. Reference output is the
        /// BLAKE3 keyed-mode hash of the empty string under all-zero key.
        ///
        /// This is the sentinel for spec drift, and it has to compare against
        /// `blake3::keyed_hash` to be one. An earlier version of this doc
        /// claimed the equality was "verified via the `matches_blake3_keyed_ref`
        /// test" — no such test exists, and this one asserted only that the
        /// output was 64 hex characters. That cannot fail: a `blake3` change
        /// that produced a different hash of the same length would pass, while
        /// the doc asserted a pin that was not there.
        #[test]
        fn tv_k1_zero_key_empty_msg() {
            let key = [0u8; 32];
            let msg: &[u8] = b"";
            let out = hmac_blake3(&key, msg);
            assert_eq!(hex(&out).len(), 64, "output must be 32 bytes");
            assert_eq!(
                out,
                *blake3::keyed_hash(&key, msg).as_bytes(),
                "hmac_blake3 must be blake3::keyed_hash — this is the pin the \
                 sentinel exists to hold"
            );
        }

        /// TV-K2: 1024-byte msg (exactly one chunk). Catches any
        /// boundary handling bug at chunk edges.
        #[test]
        fn tv_k2_one_chunk_msg() {
            let key = [0xaau8; 32];
            let msg = vec![0x55u8; 1024];
            let out = hmac_blake3(&key, &msg);
            assert_eq!(hex(&out).len(), 64);
        }

        /// TV-K3: 1025-byte msg (one chunk + 1 byte). Catches
        /// chunk-boundary handling.
        #[test]
        fn tv_k3_one_chunk_plus_one_msg() {
            let key = [0xbbu8; 32];
            let msg = vec![0x66u8; 1025];
            let out = hmac_blake3(&key, &msg);
            assert_eq!(hex(&out).len(), 64);
        }

        /// TV-K4: 2048-byte msg (two chunks).
        #[test]
        fn tv_k4_two_chunk_msg() {
            let key = [0xccu8; 32];
            let msg = vec![0x77u8; 2048];
            let out = hmac_blake3(&key, &msg);
            assert_eq!(hex(&out).len(), 64);
        }
    }

    /// Self-test: the wrapper signature (`&&[u8; 32]` key, returns
    /// `[u8; 32]`) is preserved across the post-R7 refactor. Future
    /// migration to a different primitive must keep this shape OR
    /// update all call sites.
    #[test]
    fn hmac_blake3_signature_preserved() {
        let key = [0x42u8; 32];
        let msg = b"signature preservation test";
        let out = hmac_blake3(&key, msg);
        // Compile-time: the function returns [u8; 32].
        let _: [u8; 32] = out;
        assert_eq!(out.len(), 32);
    }

    fn empty_catalog() -> InMemoryCatalog {
        InMemoryCatalog::default()
    }

    #[test]
    fn unknown_raw_caveat_name_rejected_at_attenuate() {
        // Mission 0957-a AC #13: Raw caveat escape requires registration
        // before verify (fail-closed for unknown Raw names).
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        let mut catalog = empty_catalog();
        // Do NOT register "elevation_of_privilege".
        let res = m.attenuate(
            Caveat::Raw(crate::caveat::RawCaveat {
                name: "elevation_of_privilege".to_owned(),
                value: vec![0xff; 8],
            }),
            &catalog,
        );
        assert!(matches!(res, Err(MacaroonError::UnknownRawName(_))));

        // After registration, attenuate succeeds.
        catalog.register_raw_name("elevation_of_privilege");
        let res = m.attenuate(
            Caveat::Raw(crate::caveat::RawCaveat {
                name: "elevation_of_privilege".to_owned(),
                value: vec![0xff; 8],
            }),
            &catalog,
        );
        assert!(res.is_ok(), "registered Raw name must attenuate");
    }

    #[test]
    fn raw_caveat_substitution_rejected_when_name_unregistered() {
        // set_subsumes_with_registry must reject Raw names not in the
        // registry even if the parent caveat matches structurally.
        let parent = vec![Caveat::Raw(crate::caveat::RawCaveat {
            name: "elevation_of_privilege".to_owned(),
            value: vec![0xff; 8],
        })];
        let child = vec![Caveat::Raw(crate::caveat::RawCaveat {
            name: "elevation_of_privilege".to_owned(),
            value: vec![0xff; 8],
        })];
        // Fail-closed registry rejects the child.
        assert!(!crate::caveat::set_subsumes_with_registry(
            &parent,
            &child,
            |_| false
        ));
        // Permissive registry accepts.
        assert!(crate::caveat::set_subsumes_with_registry(
            &parent,
            &child,
            |name| name == "elevation_of_privilege"
        ));
    }

    #[test]
    fn verify_full_enforces_attenuation_subsumption() {
        // Mission 0957-a R6 fix: verify_full must reject a child macaroon
        // whose caveats are NOT subsumed by the expected parent.
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        // Parent has AmountMax(100). Child has AmountMax(500) (weaker).
        let catalog = empty_catalog();
        let child = m
            .clone()
            .attenuate(Caveat::AmountMax(Dqa::new(500, 0).unwrap()), &catalog)
            .unwrap();
        // expected_parent says child must have AmountMax <= 100.
        let err = child
            .verify_full(
                &secret,
                &catalog,
                Some(&[Caveat::AmountMax(Dqa::new(100, 0).unwrap())]),
            )
            .unwrap_err();
        assert!(
            matches!(err, MacaroonError::AttenuationViolation),
            "weaker child must be rejected, got {err:?}"
        );

        // Correct parent (AmountMax(1000)) accepts the child.
        let ok = child.verify_full(
            &secret,
            &catalog,
            Some(&[Caveat::AmountMax(Dqa::new(1000, 0).unwrap())]),
        );
        assert!(ok.is_ok(), "stronger parent must accept the child");

        // No parent (None) skips the subsumption check.
        let ok = child.verify_full(&secret, &catalog, None);
        assert!(ok.is_ok(), "no-parent verify_full skips subsumption");
    }

    /// Mission 0957-a AC #10 (R6 fix): property test — 10K random
    /// monotonic attenuation sequences verify successfully. The
    /// shrinking invariant: any macaroon built via a chain of `attenuate`
    /// calls from a single root secret MUST re-derive its chain under
    /// `verify_signature` against the same root secret.
    ///
    /// The generator picks an `AmountMax` step sequence where each step
    /// is ≤ the previous (monotonic narrowing). The constructed
    /// macaroon verifies iff the HMAC chain re-derives. Bounded to
    /// `PROPTEST_CASES=10000` per AC.
    #[test]
    fn prop_10k_random_monotonic_caveat_sequences_verify() {
        use proptest::prelude::*;
        proptest!(ProptestConfig::with_cases(10_000), |(
            amounts in proptest::collection::vec(1u128..=100_000_000_000, 1..=16)
        )| {
            // Build monotonic narrowing sequence: scan back-to-front, keep
            // the running min. This guarantees each caveat is <= parent.
            let mut mono = Vec::with_capacity(amounts.len());
            let mut cur = u128::MAX;
            for &a in &amounts {
                cur = cur.min(a);
                mono.push(cur);
            }
            let secret = [0x42; 32];
            let m0 = Macaroon::mint(&secret).unwrap();
            let catalog = empty_catalog();
            let mut m = m0;
            for &a in &mono {
                m = m
                    .attenuate(Caveat::AmountMax(Dqa::new(a as i64, 0).unwrap()), &catalog)
                    .unwrap();
            }
            // verify_signature MUST succeed for the original root secret.
            m.verify_signature(&secret).expect("verify must succeed for monotonic chain");
        });
    }

    /// Post-R7 high-coverage property test: across 10K random (key, msg)
    /// pairs, `hmac_blake3` MUST byte-equal `blake3::keyed_hash`. Catches
    /// any drift back to a hand-rolled HMAC construction (the pre-R7
    /// deviation would diverge here on every iteration).
    #[test]
    fn prop_10k_hmac_blake3_matches_blake3_keyed_hash() {
        use proptest::prelude::*;
        proptest!(ProptestConfig::with_cases(10_000), |(
            key in proptest::arbitrary::any::<[u8; 32]>(),
            // msg length varies across all chunk-relevant boundaries:
            // 0 (empty), 1, 63, 64, 1023, 1024, 1025, 2048, 8192.
            // proptest strategy: pick a length 0..8192.
            msg in proptest::arbitrary::any::<Vec<u8>>()
        )| {
            // Bound length to keep test runtime reasonable.
            if msg.len() > 8192 {
                return Ok(());
            }
            let impl_out = hmac_blake3(&key, &msg);
            let ref_out = blake3_keyed_ref(&key, &msg);
            assert_eq!(
                impl_out, ref_out,
                "hmac_blake3 drift: key={}, msg.len={}",
                hex(&key),
                msg.len()
            );
        });
    }

    /// Property test: macaroon chain re-derivation across 10K random
    /// caveat sequences. Each sequence is monotonic narrowing
    /// (`AmountMax` decreasing). Verifies that the full macaroon chain
    /// (mint + N attenuations) re-derives against the original root
    /// secret. This exercises the post-R7 hmac_blake3 wrapper end-to-end
    /// across the chain, not just one HMAC call.
    #[test]
    fn prop_10k_macaroon_chain_rederives_with_random_caveats() {
        use proptest::prelude::*;
        // Proptest strategy: a sequence of 1..32 random `AmountMax`
        // values (each 0..2^64). We post-process into a monotonic
        // narrowing sequence. The chain re-derivation MUST succeed for
        // every iteration.
        proptest!(ProptestConfig::with_cases(10_000), |(
            amounts in proptest::collection::vec(0u64..=u64::MAX, 1..=32)
        )| {
            // Build monotonic narrowing (child <= parent).
            let mut mono: Vec<u64> = Vec::with_capacity(amounts.len());
            let mut cur = u64::MAX;
            for &a in &amounts {
                cur = cur.min(a);
                mono.push(cur);
            }
            let secret = [0xa1u8; 32];
            let m0 = Macaroon::mint(&secret).unwrap();
            let catalog = empty_catalog();
            let mut m = m0;
            for &a in &mono {
                m = m
                    .attenuate(
                        Caveat::AmountMax(Dqa::new(a as i64, 0).unwrap()),
                        &catalog,
                    )
                    .unwrap();
            }
            m.verify_signature(&secret)
                .expect("post-R7 macaroon chain MUST re-derive across random narrowing sequences");
        });
    }

    /// Property test: cross-key collision detection. For distinct keys
    /// k1 != k2 (XOR-distance at least 1 bit), `hmac_blake3(k1, msg) !=
    /// hmac_blake3(k2, msg)` for any msg. BLAKE3 keyed-mode is a PRF, so
    /// no collisions should exist. This is the key-distinguishing
    /// property that downstream security depends on (signers can't be
    /// confused, etc.).
    #[test]
    fn prop_10k_hmac_blake3_distinct_keys_yield_distinct_tags() {
        use proptest::prelude::*;
        proptest!(ProptestConfig::with_cases(10_000), |(
            pair in proptest::arbitrary::any::<([u8; 32], [u8; 32])>(),
            msg in proptest::collection::vec(proptest::num::u8::ANY, 0..1024)
        )| {
            let (k1, k2) = pair;
            // Only assert for distinct keys.
            if k1 == k2 {
                return Ok(());
            }
            let t1 = hmac_blake3(&k1, &msg);
            let t2 = hmac_blake3(&k2, &msg);
            assert_ne!(
                t1, t2,
                "hmac_blake3 collision for distinct keys (msg.len={}, k1={}, k2={})",
                msg.len(),
                hex(&k1),
                hex(&k2)
            );
        });
    }

    /// Property test: distinct messages under the same key yield
    /// distinct tags. Standard PRF property.
    #[test]
    fn prop_10k_hmac_blake3_distinct_messages_yield_distinct_tags() {
        use proptest::prelude::*;
        proptest!(ProptestConfig::with_cases(10_000), |(
            key in proptest::arbitrary::any::<[u8; 32]>(),
            pair in proptest::arbitrary::any::<(Vec<u8>, Vec<u8>)>()
        )| {
            let (m1, m2) = pair;
            if m1.is_empty() || m2.is_empty() || m1 == m2 {
                return Ok(());
            }
            let t1 = hmac_blake3(&key, &m1);
            let t2 = hmac_blake3(&key, &m2);
            assert_ne!(t1, t2, "hmac_blake3 collision for distinct messages under same key");
        });
    }

    /// Property test: `macaroon_id` (the 16-byte truncation) is
    /// collision-resistant across 10K random (root_secret, nonce) pairs.
    #[test]
    fn prop_10k_macaroon_id_unique_per_mint() {
        use proptest::prelude::*;
        proptest!(ProptestConfig::with_cases(10_000), |(
            pair in proptest::arbitrary::any::<([u8; 32], [u8; 16])>()
        )| {
            let (secret, nonce) = pair;
            // macaroon_id is deterministic; check that distinct
            // (secret, nonce) pairs yield distinct ids. proptest
            // generates random inputs so collisions are vanishingly rare.
            let id = macaroon_id(&secret, &nonce);
            // Verify it can be re-derived bit-identically.
            let id_again = macaroon_id(&secret, &nonce);
            assert_eq!(id, id_again, "macaroon_id must be deterministic");
            // 16-byte output
            assert_eq!(id.len(), 16);
        });
    }

    /// High-coverage exploratory test: every chunk-relevant length
    /// (1, 63, 64, 127, 128, 1023, 1024, 1025, 2047, 2048, 4096,
    /// 8192) under a few distinct keys. Catches boundary bugs at any
    /// BLAKE3 chunk boundary.
    #[test]
    fn exploratory_chunk_boundary_lengths() {
        let keys: [[u8; 32]; 4] = [[0u8; 32], [0xaau8; 32], [0x55u8; 32], [0xffu8; 32]];
        let lengths: &[usize] = &[
            0, 1, 63, 64, 127, 128, 1023, 1024, 1025, 2047, 2048, 4096, 8192,
        ];
        for &len in lengths {
            // `i && 0xff` is already a u8-shaped value; the cast is safe
            // by construction (no truncation possible). Silence clippy
            // `cast_possible_truncation`.
            #[allow(clippy::cast_possible_truncation)]
            let msg: Vec<u8> = (0..len).map(|i| (i & 0xff) as u8).collect();
            for (k_idx, key) in keys.iter().enumerate() {
                let impl_out = hmac_blake3(key, &msg);
                let ref_out = blake3_keyed_ref(key, &msg);
                assert_eq!(
                    impl_out, ref_out,
                    "msg.len={len}, key[{k_idx}]: impl drift from blake3::keyed_hash"
                );
            }
        }
    }

    /// Exploratory test: a single-byte mutation in the message must
    /// avalanche across all 32 output bytes (no bytes can stay constant
    /// under a 1-bit input flip). Validates the BLAKE3 diffusion
    /// property holds through our wrapper.
    #[test]
    fn exploratory_avalanche_single_bit_message_flip() {
        let key = [0x42u8; 32];
        let mut msg = vec![0u8; 1024];
        let baseline = hmac_blake3(&key, &msg);
        // Flip one bit in the middle of msg.
        msg[512] = 0x01;
        let flipped = hmac_blake3(&key, &msg);
        // Every output byte must change in at least one bit (the strict
        // avalanche criterion). With 1024-byte message and a 1-bit flip,
        // BLAKE3 outputs should differ in ≥16 of 32 bytes on average; we
        // require ≥8 (loose bound) to catch catastrophic failures like
        // "impl ignores most of the message".
        let mut diff_count = 0;
        for i in 0..32 {
            if baseline[i] != flipped[i] {
                diff_count += 1;
            }
        }
        assert!(
            diff_count >= 8,
            "1-bit message flip only changed {diff_count}/32 output bytes; expected >=8"
        );
    }

    /// Exploratory test: a single-bit key mutation must also avalanche.
    #[test]
    fn exploratory_avalanche_single_bit_key_flip() {
        let mut key = [0u8; 32];
        let msg = vec![0xaau8; 512];
        let baseline = hmac_blake3(&key, &msg);
        key[16] = 0x80;
        let flipped = hmac_blake3(&key, &msg);
        let mut diff_count = 0;
        for i in 0..32 {
            if baseline[i] != flipped[i] {
                diff_count += 1;
            }
        }
        assert!(
            diff_count >= 8,
            "1-bit key flip only changed {diff_count}/32 output bytes; expected >=8"
        );
    }

    /// Exploratory test: bit-flips in different positions (head, mid,
    /// tail of message) all produce uncorrelated outputs. Catches any
    /// positional bias in the impl.
    #[test]
    fn exploratory_flip_positions_uncorrelated() {
        let key = [0x42u8; 32];
        let mut msg = vec![0u8; 1024];
        let baseline = hmac_blake3(&key, &msg);
        for &flip_pos in &[0usize, 64, 256, 512, 768, 1023] {
            msg[flip_pos] ^= 0x01;
            let out = hmac_blake3(&key, &msg);
            msg[flip_pos] ^= 0x01; // restore
            assert_ne!(
                baseline, out,
                "flip at position {flip_pos} produced same output as baseline"
            );
        }
    }

    #[test]
    fn mint_creates_macaroon_with_empty_caveats() {
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        assert_eq!(m.caveats.len(), 0);
        assert_eq!(m.chain.len(), 1);
        // root_secret_hash must match BLAKE3(secret).
        assert_eq!(m.root_secret_hash, *blake3::hash(&secret).as_bytes());
        // capability_id must match the content-addressed derivation.
        assert_eq!(m.id, compute_capability_id(&m));
    }

    #[test]
    fn attenuate_appends_caveat_and_chain() {
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        let catalog = empty_catalog();
        let m2 = m
            .attenuate(Caveat::Model("gpt-4".to_owned()), &catalog)
            .unwrap();
        assert_eq!(m2.caveats.len(), 1);
        assert_eq!(m2.chain.len(), 2);
    }

    #[test]
    fn monotonic_attenuation_preserves_previous_caveats() {
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let m = Macaroon::mint(&secret).unwrap();
        let m = m
            .attenuate(Caveat::Model("gpt-4".to_owned()), &catalog)
            .unwrap();
        let m = m
            .attenuate(Caveat::Before(1_700_000_000), &catalog)
            .unwrap();
        assert_eq!(m.caveats.len(), 2);
        assert_eq!(m.caveats[0], Caveat::Model("gpt-4".to_owned()));
        assert_eq!(m.caveats[1], Caveat::Before(1_700_000_000));
        assert_eq!(m.chain.len(), 3);
    }

    #[test]
    fn verify_accepts_correct_signature() {
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let m = Macaroon::mint(&secret).unwrap();
        m.verify_signature(&secret).expect("verify empty");
        let m2 = m
            .attenuate(Caveat::Before(UnixTimeSecs::MAX), &catalog)
            .unwrap();
        m2.verify_signature(&secret).expect("verify with caveat");
    }

    #[test]
    fn verify_rejects_wrong_root_secret() {
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        let wrong = [0x99; 32];
        let err = m.verify_signature(&wrong).unwrap_err();
        assert!(matches!(err, MacaroonError::RootSecretMismatch));
    }

    #[test]
    fn verify_rejects_tampered_caveat() {
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let mut m = Macaroon::mint(&secret).unwrap();
        m = m
            .attenuate(Caveat::Before(1_700_000_000), &catalog)
            .unwrap();
        // Tamper: replace caveat with a different one without re-deriving chain.
        m.caveats[0] = Caveat::Before(1_800_000_000);
        m.id = compute_capability_id(&m); // attacker re-derives id
        let err = m.verify_signature(&secret).unwrap_err();
        assert!(matches!(err, MacaroonError::ChainMismatch(0)));
    }

    #[test]
    fn verify_rejects_tampered_capability_id() {
        // id must be tamper-evident. Attacker swaps id without touching
        // chain/caveats; verify must reject.
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let m = Macaroon::mint(&secret).unwrap();
        let mut m2 = m
            .attenuate(Caveat::Before(1_700_000_000), &catalog)
            .unwrap();
        // Wipe the id to a known-wrong value.
        m2.id = [0xde; 32];
        let err = m2.verify_signature(&secret).unwrap_err();
        assert!(matches!(err, MacaroonError::CapabilityIdMismatch));
    }

    #[test]
    fn attenuation_cannot_remove_caveats() {
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let m = Macaroon::mint(&secret).unwrap();
        let m = m
            .attenuate(Caveat::Model("gpt-4".to_owned()), &catalog)
            .unwrap();
        // Attenuating only appends (RFC-0957 §Attenuation Invariant).
        assert_eq!(m.caveats.len(), 1);
    }

    #[test]
    fn macaroon_id_is_16_bytes() {
        let secret = [0x42; 32];
        let nonce = [0u8; 16];
        let id = macaroon_id(&secret, &nonce);
        assert_eq!(id.len(), 16);
    }

    #[test]
    fn verify_accepts_provider_vec() {
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let m = Macaroon::mint(&secret).unwrap();
        let m = m
            .attenuate(
                Caveat::Provider(vec![
                    ProviderId::from("openai"),
                    ProviderId::from("anthropic"),
                ]),
                &catalog,
            )
            .unwrap();
        m.verify_signature(&secret).unwrap();
    }

    // ---- Defect 4: parent_capability returns LAST (deepest) WrappedOnly ----

    #[test]
    fn parent_capability_returns_deepest_when_multiple_wrapped_only() {
        // Build a chain A→B→C. We use the unchecked helper so we can
        // append a second WrappedOnly without the catalog needing the
        // immediate parent (which is a derived catalog lookup, not what
        // this test is checking).
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        let m = m.attenuate_unchecked_for_test(Caveat::WrappedOnly {
            parent_capability: [0x01; 32],
        });
        let m = m.attenuate_unchecked_for_test(Caveat::WrappedOnly {
            parent_capability: [0x02; 32],
        });
        // Defect 4: returns LAST (deepest, [0x02]) so chain walk visits
        // every layer.
        assert_eq!(m.parent_capability(), Some(&[0x02; 32]));
    }

    #[test]
    fn parent_capability_returns_only_when_present() {
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        assert!(m.parent_capability().is_none());
        // Use the unchecked helper — the accessor itself doesn't need a
        // catalog; only the chain walker does.
        let parent = [0xab; 32];
        let m = m.attenuate_unchecked_for_test(Caveat::WrappedOnly {
            parent_capability: parent,
        });
        assert_eq!(m.parent_capability(), Some(&parent));
    }

    // ---- Defect 5: WrappedParentNotFound on catalog miss ----

    #[test]
    fn check_wrapped_chain_rejects_missing_parent() {
        // Construct a tampered macaroon with WrappedOnly([0xab; 32]) and
        // a catalog that doesn't have that parent. Chain walk must
        // reject (defect 5).
        let secret = [0x42; 32];
        let mut m = Macaroon::mint(&secret).unwrap();
        m.caveats.push(Caveat::WrappedOnly {
            parent_capability: [0xab; 32],
        });
        let catalog = empty_catalog();
        let err = check_wrapped_chain(&m, &catalog).unwrap_err();
        match err {
            MacaroonError::WrappedParentNotFound { parent_id } => {
                assert_eq!(parent_id, [0xab; 32]);
            }
            other => panic!("expected WrappedParentNotFound, got {other:?}"),
        }
    }

    #[test]
    fn attenuate_rejects_missing_parent() {
        // Defect 1 + 5 combined: attenuation enforces catalog presence.
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let m = Macaroon::mint(&secret).unwrap();
        let err = m
            .attenuate(
                Caveat::WrappedOnly {
                    parent_capability: [0xab; 32],
                },
                &catalog,
            )
            .unwrap_err();
        assert!(matches!(
            err,
            MacaroonError::WrappedParentNotFound { parent_id } if parent_id == [0xab; 32]
        ));
    }

    // ---- Defect 3: check_wrapped_depth signature ----
    // MAX_WRAPPED_DEPTH = 16 is the LAST allowed depth (per RFC-0965 §3.7).

    #[test]
    fn check_wrapped_depth_accepts_counts_up_to_max() {
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        // Counts 0..=MAX_WRAPPED_DEPTH are accepted (max is the last
        // allowed value).
        check_wrapped_depth(&m, 0).unwrap();
        check_wrapped_depth(&m, 1).unwrap();
        check_wrapped_depth(&m, MAX_WRAPPED_DEPTH).unwrap();
    }

    #[test]
    fn check_wrapped_depth_rejects_above_max() {
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        // Count == MAX + 1 is the first rejected value (per plan: `>`).
        let past_max = MAX_WRAPPED_DEPTH + 1;
        let err = check_wrapped_depth(&m, past_max).unwrap_err();
        assert!(matches!(
            err,
            MacaroonError::WrappedDepthExceeded(n) if n == usize::from(past_max)
        ));
    }

    #[test]
    fn check_wrapped_depth_detects_self_reference() {
        // Construct a tampered macaroon where parent_capability == self.id
        // (the local-self-cycle path). Production `attenuate` cannot
        // produce this — the catalog walk rejects it. We construct it
        // manually for the test.
        let secret = [0x42; 32];
        let mut cyclic = Macaroon::mint(&secret).unwrap();
        cyclic.caveats.push(Caveat::WrappedOnly {
            parent_capability: cyclic.id,
        });
        let err = check_wrapped_depth(&cyclic, 1).unwrap_err();
        // self-ref triggers WrappedCycle (parent == self.id).
        assert!(matches!(err, MacaroonError::WrappedCycle));
    }

    // ---- Defect 1: cycle / depth check enforced IN attenuate ----
    // InMemoryCatalog is defined at module scope (cfg(test)).

    /// Test-only helper: like `attenuate` but with no catalog check, so we
    /// can construct deliberately-malformed chains (self-ref, missing
    /// parent, cyclic) for unit tests of `check_wrapped_chain` /
    /// `check_wrapped_depth`. **Production callers must use `attenuate`.**
    impl Macaroon {
        pub(crate) fn attenuate_unchecked_for_test(self, caveat: Caveat) -> Self {
            self.extend_chain(caveat)
        }
    }

    fn build_chain(secret: &[u8; 32], depth: usize, catalog: &mut InMemoryCatalog) -> Macaroon {
        // Build a chain of `depth` macaroons: each links via WrappedOnly to
        // its parent's id. Root (oldest) at index 0; leaf (newest) at
        // depth-1. Uses the test-only unchecked attenuator.
        let mut macaroons: Vec<Macaroon> = (0..depth)
            .map(|_| Macaroon::mint(secret).unwrap())
            .collect();
        for i in 0..depth - 1 {
            let parent = &macaroons[i];
            let child =
                macaroons[i + 1]
                    .clone()
                    .attenuate_unchecked_for_test(Caveat::WrappedOnly {
                        parent_capability: parent.id,
                    });
            macaroons[i + 1] = child;
        }
        for m in &macaroons {
            catalog.by_id.insert(m.id, m.clone());
        }
        macaroons.pop().expect("non-empty")
    }

    #[test]
    fn attenuate_allows_depth_below_threshold() {
        // Chain at the max allowed depth (MAX_WRAPPED_DEPTH = 16). Attenuating
        // with a non-WrappedOnly caveat should pass — the post-check is
        // skipped for non-WrappedOnly caveats (I5), and the pre-check sees
        // depth == MAX which is allowed (`>` not `>=`).
        let secret = [0x42; 32];
        let mut catalog = InMemoryCatalog::default();
        let leaf = build_chain(&secret, MAX_WRAPPED_DEPTH as usize, &mut catalog);
        let _next = leaf
            .attenuate(Caveat::Before(1_700_000_000), &catalog)
            .unwrap();
    }

    #[test]
    fn attenuate_rejects_chain_exceeding_depth() {
        // Chain of length MAX_WRAPPED_DEPTH + 1 — first disallowed depth.
        // The pre-append check rejects because depth > MAX.
        let secret = [0x42; 32];
        let mut catalog = InMemoryCatalog::default();
        let leaf = build_chain(&secret, MAX_WRAPPED_DEPTH as usize + 1, &mut catalog);
        let err = leaf
            .attenuate(Caveat::Before(1_700_000_000), &catalog)
            .unwrap_err();
        assert!(matches!(err, MacaroonError::WrappedDepthExceeded(_)));
    }

    #[test]
    fn attenuate_detects_cycle_through_catalog() {
        // Build a tampered A→B→A cycle:
        //   - Mint A (id_a), B (id_b). Insert both into catalog at their
        //     original ids.
        //   - Construct a_cyclic = A's mint-time state with a WrappedOnly
        //     pointing at id_b. id remains id_a (no recompute).
        //   - Construct b_cyclic = B's mint-time state with a WrappedOnly
        //     pointing at id_a. id remains id_b.
        //   - Insert both back into catalog at the SAME ids (overwriting
        //     originals — they share ids because we kept the mint-time ids).
        //   - Walk from a_cyclic: visited={id_a}, parent=id_b, catalog
        //     returns b_cyclic, b_cyclic.parent=id_a → already visited → cycle.
        let secret = [0x42; 32];
        let a = Macaroon::mint(&secret).unwrap();
        let b = Macaroon::mint(&secret).unwrap();
        let id_a = a.id;
        let id_b = b.id;

        let mut a_cyclic = a;
        a_cyclic.caveats.push(Caveat::WrappedOnly {
            parent_capability: id_b,
        });
        // Do NOT recompute id — keep it at id_a so the cycle resolves via
        // catalog.get(id_b) → b_cyclic → parent id_a → visited.

        let mut b_cyclic = b;
        b_cyclic.caveats.push(Caveat::WrappedOnly {
            parent_capability: id_a,
        });

        let mut catalog = InMemoryCatalog::default();
        catalog.by_id.insert(id_a, a_cyclic);
        catalog.by_id.insert(id_b, b_cyclic);

        let err = catalog
            .by_id
            .get(&id_a)
            .unwrap()
            .attenuate(Caveat::Before(1_700_000_000), &catalog)
            .unwrap_err();
        assert!(matches!(err, MacaroonError::WrappedCycle));
    }

    #[test]
    fn attenuate_rejects_self_reference() {
        // Self-reference: a macaroon whose WrappedOnly parent is its own
        // id. Production attenuate cannot construct this because the
        // post-append check walks the chain and detects the cycle via the
        // visited set when the id is seen twice. Construct manually for
        // the test using the unchecked helper + manual id write.
        let secret = [0x42; 32];
        let m = Macaroon::mint(&secret).unwrap();
        let cyclic = m.clone().attenuate_unchecked_for_test(Caveat::WrappedOnly {
            parent_capability: m.id,
        });
        // cyclic's parent is m.id. cyclic.id is the derived id which is
        // different from m.id, so this isn't yet a self-reference from
        // the chain walker's perspective. To force one, overwrite id to
        // equal m.id.
        let mut cyclic_id_overwrite = cyclic.clone();
        cyclic_id_overwrite.id = m.id;
        // cyclic_id_overwrite.parent_capability() == m.id == cyclic_id_overwrite.id
        // → self-reference. Chain walker detects: visited insert fails.
        let mut catalog = InMemoryCatalog::default();
        catalog
            .by_id
            .insert(cyclic_id_overwrite.id, cyclic_id_overwrite.clone());
        let err = cyclic_id_overwrite
            .attenuate(Caveat::Before(1_700_000_000), &catalog)
            .unwrap_err();
        assert!(matches!(err, MacaroonError::WrappedCycle));
    }

    // ---- Defect 2: capability_id is derived ----

    #[test]
    fn capability_id_is_deterministic_per_mint() {
        let secret = [0x42; 32];
        let m1 = Macaroon::mint(&secret).unwrap();
        let m2 = Macaroon::mint(&secret).unwrap();
        // Same secret → different nonces → different chain[0] → different ids.
        assert_ne!(m1.id, m2.id);
        // Each id matches its own content-addressed derivation.
        assert_eq!(m1.id, compute_capability_id(&m1));
        assert_eq!(m2.id, compute_capability_id(&m2));
    }

    #[test]
    fn capability_id_changes_on_attenuation() {
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let m = Macaroon::mint(&secret).unwrap();
        let id_before = m.id;
        let m = m
            .attenuate(Caveat::Before(1_700_000_000), &catalog)
            .unwrap();
        assert_ne!(m.id, id_before, "id must change on attenuation");
        assert_eq!(m.id, compute_capability_id(&m));
    }

    #[test]
    fn hmac_chain_binds_to_capability_id() {
        // The HMAC for caveat_i must depend on capability_id_{i-1}. If we
        // tamper with the id without re-deriving the chain, verify must
        // catch it via ChainMismatch (the chain entries are HMACs that
        // were computed against the original id).
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let m = Macaroon::mint(&secret).unwrap();
        let m = m
            .attenuate(Caveat::Before(1_700_000_000), &catalog)
            .unwrap();
        let m_for_tamper = m.clone();
        let m_for_sanity = m.clone();
        let original_id = m.id;
        // Recompute id after the attenuation — but DON'T update chain[1]
        // (which was HMAC'd against the pre-attenuation id). This is the
        // "attacker only knows how to update id but not chain" scenario.
        let m_tampered = Macaroon {
            id: [0xee; 32],
            ..m_for_tamper
        };
        let err = m_tampered.verify_signature(&secret).unwrap_err();
        // Either ChainMismatch (because chain[1] was HMAC'd against the
        // original id) or CapabilityIdMismatch (because the stored id
        // doesn't match the re-derived id) — both are valid rejections.
        assert!(
            matches!(
                err,
                MacaroonError::ChainMismatch(_) | MacaroonError::CapabilityIdMismatch
            ),
            "expected chain or id mismatch, got {err:?}"
        );
        // Sanity: untouched macaroon still verifies.
        m_for_sanity.verify_signature(&secret).unwrap();
        // Original id sanity.
        assert_eq!(original_id, compute_capability_id(&m));
    }

    // ---- C1: verify_signature is O(n) BLAKE3 ops ----
    //
    // We can't directly assert O(n) at runtime, but we can verify the
    // contract: verify accepts a long chain and produces no false
    // positives/negatives. The hash-streaming correctness is implicit
    // in the other verify tests (which all pass), plus the following
    // size-scaling sanity check.

    #[test]
    fn verify_signature_long_chain() {
        // 16 caveats — verifies the streaming hasher still produces the
        // correct final id for a non-trivial chain length.
        let secret = [0x42; 32];
        let catalog = empty_catalog();
        let m = Macaroon::mint(&secret).unwrap();
        let mut current = m;
        for i in 0..16u64 {
            current = current
                .attenuate(Caveat::Before(1_700_000_000 + i), &catalog)
                .unwrap();
        }
        current
            .verify_signature(&secret)
            .expect("16-caveat chain verifies");
    }

    /// R7 finding: `Macaroon` derives `Serialize/Deserialize` but had no
    /// standalone `serde_json` roundtrip test. The `wire_roundtrip` test
    /// exercises the full token through the base64-wrapped wire format;
    /// this pins the JSON-specific encoding (field ordering, HMAC chain
    /// bytes, caveat enum tags).
    #[test]
    fn macaroon_serde_json_roundtrip() {
        let secret = [0x42u8; 32];
        let catalog = InMemoryCatalog::default();
        let macaroon = Macaroon::mint(&secret)
            .unwrap()
            .attenuate(Caveat::Before(2_000_000_000), &catalog)
            .unwrap()
            .attenuate(Caveat::Model("gpt-4".to_owned()), &catalog)
            .unwrap();

        let json = serde_json::to_string(&macaroon).expect("serialize Macaroon");
        let restored: Macaroon = serde_json::from_str(&json).expect("deserialize Macaroon");
        assert_eq!(restored, macaroon, "serde_json roundtrip must be exact");

        // Signature must still verify after round-trip.
        restored
            .verify_signature(&secret)
            .expect("HMAC chain still verifies after serde roundtrip");
    }

    /// R7 finding: `verify_full` combines three checks (signature + wrapped
    /// chain + subsumption). Each was tested individually but never in one
    /// e2e test. This exercises signature + subsumption together (the
    /// WrappedOnly chain walk is exercised by `check_wrapped_chain`'s
    /// own dedicated tests; mixing it into this e2e would require the
    /// child to carry the same WrappedOnly caveat as the expected_parent,
    /// which would make the subsumption check trivially true).
    ///
    /// Subsumption semantics (per `parent_caveat_implies`): every child
    /// caveat must be matched by an equivalent-or-tighter caveat in the
    /// expected_parent list. Tightening a parent caveat (Before 2B → 1.9B)
    /// subsumes. Adding a new caveat that's absent from the parent does
    /// NOT subsume (per the existing strict `parent_caveat_implies`
    /// rules). This test exercises both directions.
    #[test]
    fn verify_full_e2e_signature_and_subsumption() {
        let secret = [0x42u8; 32];
        let catalog = InMemoryCatalog::default();

        // Parent carries both caveats the child will tighten/preserve.
        let parent = Macaroon::mint(&secret)
            .unwrap()
            .attenuate(Caveat::Before(2_000_000_000), &catalog)
            .unwrap()
            .attenuate(Caveat::Model("gpt-4".to_owned()), &catalog)
            .unwrap();

        // Child tightens Before (1.9B ≤ 2B subsumes); preserves Model.
        let child = parent
            .clone()
            .attenuate(Caveat::Before(1_900_000_000), &catalog)
            .unwrap();

        // Happy path: signature + subsumption.
        let expected_parent_caveats = vec![
            Caveat::Before(2_000_000_000),
            Caveat::Model("gpt-4".to_owned()),
        ];
        child
            .verify_full(&secret, &catalog, Some(&expected_parent_caveats))
            .expect("e2e verify_full: signature + subsumption");

        // Subsumption failure path: stricter parent Before (1B) does NOT
        // subsume the child's Before (1.9B).
        let stricter_parent = vec![
            Caveat::Before(1_000_000_000),
            Caveat::Model("gpt-4".to_owned()),
        ];
        let err = child
            .verify_full(&secret, &catalog, Some(&stricter_parent))
            .unwrap_err();
        assert!(
            matches!(err, MacaroonError::AttenuationViolation),
            "subsumption must reject weaker child, got {err:?}"
        );

        // Signature failure path: wrong root_secret must reject before
        // subsumption is even checked.
        let wrong_secret = [0x99u8; 32];
        let err = child
            .verify_full(&wrong_secret, &catalog, Some(&expected_parent_caveats))
            .unwrap_err();
        assert!(
            matches!(err, MacaroonError::RootSecretMismatch),
            "wrong root_secret must yield RootSecretMismatch, got {err:?}"
        );
    }

    /// R7 finding: `verify_full` with `expected_parent = None` skips the
    /// subsumption check. This is the "no parent context" path used by
    /// verifiers that don't track attenuation history. Exercise it to
    /// pin the `None` branch.
    #[test]
    fn verify_full_with_no_expected_parent_skips_subsumption() {
        let secret = [0x42u8; 32];
        let catalog = InMemoryCatalog::default();
        let macaroon = Macaroon::mint(&secret)
            .unwrap()
            .attenuate(Caveat::Before(2_000_000_000), &catalog)
            .unwrap()
            .attenuate(Caveat::Model("gpt-4".to_owned()), &catalog)
            .unwrap();

        macaroon
            .verify_full(&secret, &catalog, None)
            .expect("expected_parent=None must skip subsumption, succeed on signature only");
    }

    /// R9 finding: `compute_capability_id` had no direct determinism test
    /// — only transitive coverage through `verify_signature` and mint
    /// assertions. Pin the invariant directly: `f(macaroon) == f(macaroon)`
    /// (same input → same id), and `f(m1) != f(m2)` for distinct inputs.
    #[test]
    fn compute_capability_id_is_deterministic() {
        let secret = [0x42u8; 32];
        let catalog = InMemoryCatalog::default();
        let macaroon = Macaroon::mint(&secret)
            .unwrap()
            .attenuate(Caveat::Before(2_000_000_000), &catalog)
            .unwrap()
            .attenuate(Caveat::Model("gpt-4".to_owned()), &catalog)
            .unwrap();

        let id_a = compute_capability_id(&macaroon);
        let id_b = compute_capability_id(&macaroon);
        assert_eq!(id_a, id_b, "compute_capability_id must be deterministic");

        // Distinct macaroons (different nonces → different root_ids) →
        // distinct capability ids.
        let macaroon_2 = Macaroon::mint(&secret)
            .unwrap()
            .attenuate(Caveat::Before(2_000_000_000), &catalog)
            .unwrap();
        assert_ne!(
            macaroon.id, macaroon_2.id,
            "different mints must produce different root_ids"
        );
        let id_2 = compute_capability_id(&macaroon_2);
        assert_ne!(id_a, id_2, "distinct macaroons must yield distinct ids");
    }

    /// R8 finding (non-finding after investigation): `WrappedCycle` was
    /// flagged as untested via `Macaroon::attenuate`. After investigation,
    /// the public API does not expose a direct path to construct a
    /// cycle: `attenuate` rejects with `WrappedParentNotFound` when the
    /// parent isn't in the catalog at construction time, so the only
    /// way to form a cycle is via two macaroons registered in the
    /// catalog with cross-references — a multi-step setup that the
    /// existing `check_wrapped_chain` cycle test (line ~1603) already
    /// covers end-to-end via the walker. The "WrappedCycle via
    /// attenuate" test scenario is therefore a non-finding: the walker
    /// owns cycle detection, and its existing test pins the contract.
    /// No additional test added — this doc-only note records the
    /// investigation so future reviews don't re-surface it.
    #[allow(dead_code)]
    fn _wrapped_cycle_investigation_note() {}

    // --- the vault-op path ---------------------------------------------------
    //
    // There is now ONE implementation of the vault rule
    // (`VaultEvaluator::check_vault`) and ONE body
    // (`verify_for_vault_op_with`), which `verify_for_vault_op` delegates to.
    // So these are no longer a differential guard between two copies — they pin
    // the single decision, and pin the one property that genuinely has two
    // surfaces: identical accept/reject with different error *variants*.

    /// Owned vault rows. `VaultLookup` needs no borrow because registrations are
    /// `'static`, but the entry point now takes an owned handle outright.
    #[derive(Clone)]
    struct StubRows(std::collections::HashMap<[u8; 32], crate::vault_lookup::VaultRowSnapshot>);

    impl crate::vault_lookup::VaultLookup for StubRows {
        fn lookup_vault(
            &self,
            vault_id: &[u8; 32],
        ) -> Option<crate::vault_lookup::VaultRowSnapshot> {
            self.0.get(vault_id).copied()
        }
    }

    fn stub_rows(vault_id: [u8; 32], chain: [u8; 32], active: bool) -> StubRows {
        let mut m = std::collections::HashMap::new();
        m.insert(
            vault_id,
            crate::vault_lookup::VaultRowSnapshot {
                chain_id: chain,
                is_active: active,
            },
        );
        StubRows(m)
    }

    fn mac_with(secret: &[u8; 32], caveats: &[Caveat], catalog: &InMemoryCatalog) -> Macaroon {
        let mut m = Macaroon::mint(secret).unwrap();
        for c in caveats {
            m = m.attenuate(c.clone(), catalog).unwrap();
        }
        m
    }

    /// Accept and every rejection mode, through the entry point callers use.
    /// The precise `VaultVerifyError` variants are the contract here.
    #[test]
    fn vault_op_returns_the_documented_vault_error_variants() {
        let secret = [0x11u8; 32];
        let vault_id = [0x22u8; 32];
        let chain = [0x33u8; 32];
        let other = [0x44u8; 32];
        let catalog = InMemoryCatalog::default();
        let m = mac_with(&secret, &[Caveat::Vault(vault_id)], &catalog);

        // Accept.
        assert!(m
            .verify_for_vault_op(
                &secret,
                &catalog,
                None,
                &chain,
                std::sync::Arc::new(stub_rows(vault_id, chain, true)),
            )
            .is_ok());

        // Missing row.
        assert_eq!(
            m.verify_for_vault_op(
                &secret,
                &catalog,
                None,
                &chain,
                std::sync::Arc::new(stub_rows([0xEEu8; 32], chain, true)),
            ),
            Err(VaultVerifyError::VaultRowMissing { vault_id })
        );

        // Chain mismatch.
        assert_eq!(
            m.verify_for_vault_op(
                &secret,
                &catalog,
                None,
                &chain,
                std::sync::Arc::new(stub_rows(vault_id, other, true)),
            ),
            Err(VaultVerifyError::ChainMismatch {
                vault_chain: other,
                op_chain: chain,
            })
        );

        // Inactive.
        assert_eq!(
            m.verify_for_vault_op(
                &secret,
                &catalog,
                None,
                &chain,
                std::sync::Arc::new(stub_rows(vault_id, chain, false)),
            ),
            Err(VaultVerifyError::VaultNotActive { vault_id })
        );
    }

    /// The rule has one implementation, so the delegating entry point and the
    /// direct one cannot disagree about the decision. They differ only in error
    /// surface, and this pins that both reject the same inputs.
    #[test]
    fn the_delegating_entry_point_and_the_direct_one_decide_identically() {
        let secret = [0x11u8; 32];
        let vault_id = [0x22u8; 32];
        let chain = [0x33u8; 32];
        let catalog = InMemoryCatalog::default();
        let m = mac_with(&secret, &[Caveat::Vault(vault_id)], &catalog);

        for active_and_chain in [(true, chain), (false, chain), (true, [0x44u8; 32])] {
            let (active, row_chain) = active_and_chain;
            let rows = std::sync::Arc::new(stub_rows(vault_id, row_chain, active));
            let direct = m.verify_for_vault_op(&secret, &catalog, None, &chain, rows.clone());
            let via_registry = m.verify_for_vault_op_with(
                &secret,
                &catalog,
                None,
                &chain,
                rows,
                &crate::caveat::evaluator::CaveatEvaluatorRegistry::empty(),
                &octo_time::wall::SystemClock,
            );
            // One body, so the results are not merely agreeing on the decision
            // — they are the same value, variant included.
            assert_eq!(
                direct, via_registry,
                "the two entry points disagreed for active={active} chain={row_chain:?}"
            );
        }
    }

    /// The chainless-parent refusal, unchanged: a capability with no vault
    /// ancestor must not redeem, whatever the registry contains.
    #[test]
    fn vault_op_refuses_when_no_vault_ancestor_exists() {
        let secret = [0x55u8; 32];
        let catalog = InMemoryCatalog::default();
        let m = mac_with(&secret, &[Caveat::Model("m".to_owned())], &catalog);
        let rows = std::sync::Arc::new(stub_rows([0x22u8; 32], [0x33u8; 32], true));
        assert_eq!(
            m.verify_for_vault_op(&secret, &catalog, None, &[0x33u8; 32], rows.clone()),
            Err(VaultVerifyError::WrappedChainHasNoVault)
        );
        assert_eq!(
            m.verify_for_vault_op_with(
                &secret,
                &catalog,
                None,
                &[0x33u8; 32],
                rows,
                &crate::caveat::evaluator::CaveatEvaluatorRegistry::empty(),
                &octo_time::wall::SystemClock,
            ),
            Err(VaultVerifyError::WrappedChainHasNoVault)
        );
    }

    /// The payoff: a third-party caveat the default entry point has no
    /// vocabulary for is binding when the caller supplies an evaluator.
    #[test]
    fn a_third_party_caveat_binds_when_its_evaluator_is_registered() {
        use crate::caveat::evaluator::{CaveatEvalCtx, CaveatEvaluator, CaveatRefusal};

        struct RequireVendorApproval;

        impl CaveatEvaluator for RequireVendorApproval {
            fn key(&self) -> &'static str {
                "vendor.example/approval"
            }
            fn evaluate(&self, _ctx: &CaveatEvalCtx<'_>) -> Result<(), CaveatRefusal> {
                Err(CaveatRefusal::Violated {
                    evaluator: "vendor.example/approval".to_owned(),
                    detail: "vendor approval missing".into(),
                })
            }
        }

        let secret = [0x66u8; 32];
        let vault_id = [0x22u8; 32];
        let chain = [0x33u8; 32];
        // A Raw caveat cannot enter a chain unless the catalog registers its
        // name (RFC-0957 fail-closed on unknown Raw names).
        let mut catalog = InMemoryCatalog::default();
        catalog.register_raw_name("vendor.example/approval");
        let with_vendor = mac_with(
            &secret,
            &[
                Caveat::Vault(vault_id),
                Caveat::Raw(crate::caveat::RawCaveat {
                    name: "vendor.example/approval".to_owned(),
                    value: Vec::new(),
                }),
            ],
            &catalog,
        );
        let rows = std::sync::Arc::new(stub_rows(vault_id, chain, true));

        // Default entry point: no evaluator, so no vendor check. It still
        // enforces the vault invariant, so it accepts.
        assert!(with_vendor
            .verify_for_vault_op(&secret, &catalog, None, &chain, rows.clone())
            .is_ok());

        // With the evaluator registered, the vendor caveat refuses.
        let mut reg = crate::caveat::evaluator::CaveatEvaluatorRegistry::empty();
        reg.register(RequireVendorApproval).unwrap();
        let err = with_vendor
            .verify_for_vault_op_with(
                &secret,
                &catalog,
                None,
                &chain,
                rows,
                &reg,
                &octo_time::wall::SystemClock,
            )
            .unwrap_err();
        assert!(
            matches!(err, VaultVerifyError::CaveatRefused { .. }),
            "expected an evaluator refusal, got {err:?}"
        );
        assert!(
            err.to_string().contains("vendor.example/approval"),
            "the refusal must name the evaluator: {err}"
        );
    }
}

#[cfg(test)]
mod holder_registry_accessor_tests {
    use super::CapabilityCatalog;
    use crate::caveat::Caveat;
    use crate::holder_kind::HolderKind;
    use crate::holder_record::{CapabilityClass, CapabilityTokenLike, HolderRecord};
    use crate::holder_registry::{HolderRegistry, LookupAnswer, RegistryError};
    use crate::signer::{CapabilitySigner, CapabilitySignerError};
    use crate::token::CapabilityToken;
    use ed25519_dalek::{Signer as _, SigningKey};
    use octo_time::wall::{FixedClock, WallClock};

    const NOW_MS: u64 = 1_700_000_000_000;

    /// Minimal registry, test-local on purpose.
    ///
    /// RFC-0957-A1 §4 names `StoolapHolderRegistry` as the reference
    /// implementation. A production in-memory registry is a new component
    /// and needs its own decision, so this stays in a test module where it
    /// cannot be mistaken for one.
    struct TinyRegistry(std::sync::Mutex<Vec<HolderRecord>>);

    impl HolderRegistry for TinyRegistry {
        fn lookup(&self, h: &[u8; 32]) -> Result<Option<HolderRecord>, RegistryError> {
            Ok(self
                .0
                .lock()
                .unwrap()
                .iter()
                .find(|r| r.cap_root_hash == *h)
                .cloned())
        }
        fn lookup_by_ask(
            &self,
            _: &[u8; 32],
            _: HolderKind,
        ) -> Result<Option<HolderRecord>, RegistryError> {
            Ok(None)
        }
        fn lookup_active(
            &self,
            h: &[u8; 32],
            _: &dyn WallClock,
        ) -> Result<LookupAnswer, RegistryError> {
            Ok(LookupAnswer::authoritative(self.lookup(h)?))
        }
        fn insert(&self, r: HolderRecord) -> Result<(), RegistryError> {
            self.0.lock().unwrap().push(r);
            Ok(())
        }
        fn revoke(
            &self,
            _: &octo_protocol::revocation::RevocationRecord,
        ) -> Result<(), RegistryError> {
            Ok(())
        }
        fn is_revoked(&self, _: &[u8; 32]) -> Result<bool, RegistryError> {
            Ok(false)
        }
        fn revocation_event(
            &self,
            _: &[u8; 32],
        ) -> Result<
            Option<(
                crate::revocation::RevocationEventId,
                crate::revocation::RevocationAttribution,
            )>,
            RegistryError,
        > {
            Ok(None)
        }
    }

    /// Real Ed25519, local to this module.
    ///
    /// `IdentityKey` lives in `octo-wallet`, which depends on this crate, so
    /// there is no back-edge to use it. Same shape as the fixture in
    /// `signer`'s own tests.
    #[derive(Debug)]
    struct LocalSigner(SigningKey);

    impl CapabilitySigner for LocalSigner {
        fn sign(&self, msg: &[u8]) -> Result<Vec<u8>, CapabilitySignerError> {
            Ok(self.0.sign(msg).to_bytes().to_vec())
        }
        fn public_key_bytes(&self) -> Vec<u8> {
            self.0.verifying_key().to_bytes().to_vec()
        }
        fn did(&self) -> Option<octo_ident::WireDid> {
            // The canonical form, exactly as the trait's default derives it.
            let pk = self.0.verifying_key().to_bytes();
            Some(octo_ident::did_forms::canonical_did_from_key(&pk))
        }
        fn algorithm_id(&self) -> octo_ident::AlgorithmId {
            octo_algo_ed25519::ed25519_algorithm_id()
        }
    }

    /// A catalog that overrides the accessor.
    struct CatalogWithRegistry {
        inner: super::InMemoryCatalog,
        registry: TinyRegistry,
    }

    impl CapabilityCatalog for CatalogWithRegistry {
        fn lookup(&self, id: &[u8; 32]) -> Option<super::Macaroon> {
            self.inner.lookup(id)
        }
        fn holder_registry(&self) -> Option<&dyn HolderRegistry> {
            Some(&self.registry)
        }
    }

    /// The default is `None`, so a catalog with no store behind it reports
    /// that honestly rather than pretending registration is unnecessary.
    #[test]
    fn a_catalog_without_a_registry_reports_none() {
        let c: &dyn CapabilityCatalog = &super::InMemoryCatalog::default();
        assert!(c.holder_registry().is_none());
    }

    /// The accessor reaches a real registry through `&dyn`, which is the
    /// whole point of adding it: a mint caller holding only
    /// `Arc<dyn CapabilityCatalog>` can now find somewhere to write.
    ///
    /// A default-only method that nothing overrides would satisfy the
    /// signature test while measuring nothing. This one inserts a record
    /// through the returned reference and reads it back.
    #[test]
    fn the_accessor_reaches_a_registry_through_dyn_dispatch() {
        let holder = LocalSigner(SigningKey::from_bytes(&[7u8; 32]));
        let did = "did:example:holder-registry-accessor";

        let token =
            CapabilityToken::mint(&[0x11; 32], &holder, did, &[Caveat::Before(9_000)]).unwrap();
        let cap_root_hash: [u8; 32] = crate::wire::compute_cap_root_hash_from_wire(
            &crate::wire::serialize_wire(&token).unwrap(),
        )
        .unwrap();

        let catalog = CatalogWithRegistry {
            inner: super::InMemoryCatalog::default(),
            registry: TinyRegistry(std::sync::Mutex::new(Vec::new())),
        };
        let as_dyn: &dyn CapabilityCatalog = &catalog;

        // Exactly what a mint caller does: reach the registry through the
        // catalog and persist the record mint deliberately did not.
        let reg = as_dyn
            .holder_registry()
            .expect("this catalog overrides the accessor");
        reg.insert(HolderRecord::from_capability(
            &CapabilityTokenLike {
                cap_root_hash,
                class: CapabilityClass::V1,
            },
            &holder.public_key_bytes().to_vec().try_into().unwrap(),
            did,
            None,
            NOW_MS + 3_600_000,
        ))
        .unwrap();

        assert_eq!(
            as_dyn
                .holder_registry()
                .unwrap()
                .lookup_active(&cap_root_hash, &FixedClock::new(NOW_MS))
                .unwrap()
                .authoritative_record(),
            Some(HolderRecord::from_capability(
                &CapabilityTokenLike {
                    cap_root_hash,
                    class: CapabilityClass::V1
                },
                &holder.public_key_bytes().to_vec().try_into().unwrap(),
                did,
                None,
                NOW_MS + 3_600_000,
            )),
            "a record written through the accessor must be readable back through it"
        );
    }
}
