---
name: the-node-envelope-id-is-never-recomputed-on-receive
description: "NodeEnvelope.envelope_id is computed by compute_envelope_id at construction and never recomputed on any receive path, so the signature covers a claimed id rather than a derived one and nonce, expires_at_unix_ms, to_node_id, payload_kind and version_tag are unauthenticated. A captured signed envelope can be re-addressed or re-kinded and still verify. For a capability-only or proof-only authorization vector, checks 8 and 9 are bypassed with a fresh id and a fresh nonce, giving unlimited replay. DeterministicEnvelope, the DOT transport envelope, does recompute derive_envelope_id before verifying, so the NodeEnvelope path is missing the check its sibling has."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0871
    - RFC-0875
    - RFC-0872
---

# Mission `the-node-envelope-id-is-never-recomputed-on-receive` v1.0

## Status

Open. Found by the round-3 independent closure lens as R-2, and it refutes a
claim the node-path plan's author made and reported as verified: that the reply
authentication chain signature to envelope_id to nonce to request.envelope_id
"holds". The derivation links exist; no receiver enforces them. See
`docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md`.

## Correction — what has landed since this was filed (2026-12-09, `e3c7a3ab6`)

**The finding below describes the tree as it was.** Most of it no longer holds,
and a reader who takes §The finding as current will conclude the opposite of the
truth. Measured at HEAD:

| Claim in §The finding                                                              | Status at HEAD                                                                                                                                                                                                                             |
| ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| "`ReferenceDispatcher::admit` never checks"                                        | **False.** `crates/octo-protocol/src/dispatch.rs` now runs **Check 1b** — it recomputes `compute_envelope_id` and refuses a mismatch with `ProtocolError::EnvelopeIdMismatch { claimed, computed }` (`crates/octo-protocol/src/error.rs`). |
| "A captured signed envelope can be re-addressed"                                   | **False.** A `to_node_id` mutation is refused (`crates/octo-protocol/tests/tv_0875_admission_check_set.rs`, the re-addressed case).                                                                                                        |
| "…or re-kinded"                                                                    | **False.** A `payload_kind` mutation is refused (same file, the re-kinded case).                                                                                                                                                           |
| "…and the signature still verifies"                                                | **False.** An `expires_at_unix_ms` rewrite is refused (same file), and so is a mutated payload.                                                                                                                                            |
| "`evict_expired` calls `retain(\|_\| true)`, a no-op"                              | **False.** The set is bounded at `MAX_SEEN_ENVELOPE_IDS` with oldest-first eviction in `record_envelope_id`, and the no-op predicate is gone.                                                                                              |
| "an authorization vector with no `Authorization::Signature` replays without limit" | **Still true, and now delegated by design** — see AC5 below.                                                                                                                                                                               |

**RFC-0875 v1.5 (2026-12-07) is the amendment that landed this.** Its
version-history row records Check 1b, the bounded seen-id set, and the new error
variant, and states plainly that this "is what makes RFC-0872's
transitive-coverage claim true".

**The residual RFC-0875 states rather than hides:** an evicted id is no longer
refused, so an envelope whose id was evicted can be replayed — the same shape as
RFC-0858's item 13. Bounding the set met AC6; it did not make replay impossible.

**What is still open** is AC5, AC7 and AC8, and each is now sharper than as
written:

- **AC5 is superseded, not met.** The check set is **signature-only by design**:
  `dispatch.rs` states that a `Capability`, a `Proof` or a `ThresholdSignature`
  authorization is **not** verified by it, and that the consuming handler must
  verify that authorization itself (RFC-0957 / RFC-0958). So the obligation
  **moved to the handlers**; it did not close. Whether every handler discharges
  it is **not verified here**, and a handler that does not is an unauthenticated
  path of exactly the kind this mission was filed for.
- **AC7 is open, and its second half is false.** RFC-0872's sentence still
  stands in `rfcs/accepted/networking/0872-specialized-node-identity-and-response-envelope.md`;
  RFC-0875 scopes it to "every path that runs this check set, and explicitly does
  **not** hold on a receive path that never calls `admit`". The sibling mission
  `the-quota-router-receive-path-authenticates-nothing` records that the
  `QuotaRouterHandler` receive path never calls `admit` — so the claim is scoped
  to a set that excludes a live receive path.
- **AC8 is open.** No gate in
  `crates/octo-cli/tests/security_regressions.rs` fails when a receive path
  consumes `envelope_id` without recomputing it; the file's `envelope_id`
  references belong to the M-15 adapter-canonicalize gate, which is a different
  property.

## The finding

`compute_envelope_id` in `crates/octo-protocol/src/signing.rs` hashes the
envelope with `envelope_id` zeroed and `authorization` cleared. Its only
non-test caller is `crates/octo-protocol/src/envelope.rs`, inside
`NodeEnvelope::build` — that is, **construction**.

`ReferenceDispatcher::admit` never checks
`envelope.envelope_id == compute_envelope_id(&envelope)`. It uses the id as an
opaque seen-set key (check 8) and as the input to `signature_preimage` (check
10). So the signature is computed over a **claimed** id, and every field the id
is supposed to bind is unauthenticated:

- `nonce`
- `expires_at_unix_ms`
- `to_node_id`
- `payload_kind`
- `version_tag`

**The sibling envelope does the check the node envelope does not.**
`DeterministicEnvelope::verify` recomputes `derive_envelope_id` and then
verifies the signature, which is why the m15 guard can assert a meaningful
property for adapters. `NodeEnvelope` has no equivalent, so check 10 verifies a
signature over an attacker-supplied digest.

### What follows

1. **Re-addressing and re-kinding.** A captured signed envelope can have its
   `to_node_id`, `payload_kind` or `expires_at_unix_ms` changed while keeping the
   original `envelope_id` and `authorization`, and the signature still verifies.
2. **Unlimited replay for a capability-only or proof-only vector.** Checks 8 and
   9 key on `envelope_id` and on `(from_did, nonce)`. A vector containing only
   `Authorization::Capability` or `Authorization::Proof` binds nothing to
   `from_did`, so an attacker supplies a fresh id and a fresh nonce and replays
   without limit.
3. **Permanent pre-claim.** `ValidationCache::seen_envelope_ids` is never
   evicted — `evict_expired` calls `retain(|_| true)`, a no-op — so a
   predictable id can be pre-claimed for the process lifetime.

### The RFC's own claim

RFC-0872 states that the expiry "is covered by the response's signature,
transitively: `compute_envelope_id` hashes the envelope with the expiry field
included, and the signature covers the envelope id". That is true only if the
receiver recomputes the id. It does not, so the transitive coverage the RFC
asserts does not exist.

This also means the node-path plan's B3a — "verify before completing, with no
wire change" — rests on a chain that no receive path enforces. Recomputing
`response_nonce` against a pending id and verifying the signature proves only
that the holder of a self-chosen `from_did` key knew a public, and in the
quota-router's case guessable, request id.

## What must be true when this closes

- `admit` recomputes the envelope id and refuses a mismatch, as a check in the
  ordered set, before the authorization vector is trusted.
- RFC-0872's transitive-coverage sentence is corrected, or the check it assumes
  is made real. One of the two; a document asserting a property the code does not
  have is itself the defect.
- The capability-only and proof-only hole is closed independently, because
  recomputing the id does not close it: a vector with no
  `Authorization::Signature` binds nothing to `from_did` even with a correct id.
- `seen_envelope_ids` is bounded, since a correct id check makes id pre-claim a
  stronger attack rather than a weaker one.

## Acceptance criteria

- [x] AC1 — `admit` refuses an envelope whose `envelope_id` does not equal
      `compute_envelope_id(&envelope)`, with a test per mutated field.
      **Met** by Check 1b in `crates/octo-protocol/src/dispatch.rs`, which runs
      before the replay reservation and before the authorization vector is
      trusted. **Caveat:** the per-field tests I verified cover `payload`,
      `to_node_id`, `payload_kind` and `expires_at_unix_ms`; a `nonce` or
      `version_tag` mutation is refused by the same check, but I found no
      dedicated test for either, so "a test per mutated field" is met for four
      of the six fields the finding names.
- [x] AC2 — a captured signed envelope whose `to_node_id` is changed is refused.
      **Met** — `crates/octo-protocol/tests/tv_0875_admission_check_set.rs`, the
      re-addressed case.
- [x] AC3 — a captured signed envelope whose `payload_kind` is changed is
      refused. **Met** — same file, the re-kinded case.
- [x] AC4 — a captured signed envelope whose `expires_at_unix_ms` is changed is
      refused. **Met** — same file, the rewritten-expiry case.
- [ ] AC5 — an authorization vector containing no `Authorization::Signature` is
      refused, closing the capability-only and proof-only hole.
      **Superseded by RFC-0875 v1.5, and not met.** The check set is
      signature-only by design and states that a `Capability`, a `Proof` or a
      `ThresholdSignature` is not verified by it; the consuming handler must
      verify that authorization itself (RFC-0957 / RFC-0958). The hole moved
      rather than closed, and whether every handler discharges the moved
      obligation is unverified. A claimant should re-scope this AC against the
      handlers rather than against `admit`.
- [x] AC6 — `ValidationCache::seen_envelope_ids` is bounded, with a test that
      proves the bound holds. **Met** — bounded at `MAX_SEEN_ENVELOPE_IDS` with
      oldest-first eviction in `record_envelope_id`. RFC-0875 states the
      residual: an evicted id is no longer refused, so it can be replayed.
- [ ] AC7 — RFC-0872's transitive-coverage claim is corrected, or a gate proves
      the recomputation happens on every receive path.
      **Open, and its second half is false.** RFC-0872's sentence still stands;
      RFC-0875 scopes it to paths that run the check set and says explicitly
      that it does not hold on a path that never calls `admit` — and
      `the-quota-router-receive-path-authenticates-nothing` records a live
      receive path that never does.
- [ ] AC8 — a gate exists that fails if a new receive path consumes
      `envelope_id` without recomputing it, mutation-checked.
      **Open.** No such gate exists in
      `crates/octo-cli/tests/security_regressions.rs`.

## Out of scope

The transport signature and the onion path. The `QuotaRouterHandler` receive
path's missing `admit`, which is the sibling mission
`the-quota-router-receive-path-authenticates-nothing`.

## Related

- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md` — R3-A,
  R-2
- `docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md`
  — §13 R3-A
