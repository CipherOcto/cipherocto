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

- [ ] AC1 — `admit` refuses an envelope whose `envelope_id` does not equal
      `compute_envelope_id(&envelope)`, with a test per mutated field.
- [ ] AC2 — a captured signed envelope whose `to_node_id` is changed is refused.
- [ ] AC3 — a captured signed envelope whose `payload_kind` is changed is
      refused.
- [ ] AC4 — a captured signed envelope whose `expires_at_unix_ms` is changed is
      refused.
- [ ] AC5 — an authorization vector containing no `Authorization::Signature` is
      refused, closing the capability-only and proof-only hole.
- [ ] AC6 — `ValidationCache::seen_envelope_ids` is bounded, with a test that
      proves the bound holds.
- [ ] AC7 — RFC-0872's transitive-coverage claim is corrected, or a gate proves
      the recomputation happens on every receive path.
- [ ] AC8 — a gate exists that fails if a new receive path consumes
      `envelope_id` without recomputing it, mutation-checked.

## Out of scope

The transport signature and the onion path. The `QuotaRouterHandler` receive
path's missing `admit`, which is the sibling mission
`the-quota-router-receive-path-authenticates-nothing`.

## Related

- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md` — R3-A,
  R-2
- `docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md`
  — §13 R3-A
