---
name: 0968-c-governance-proof-verification
description: "Open. The signature, quorum-distinctness, and internal set-hash checks are implemented on all three recorder governance paths (suspension, slash, retirement), each mutation-verified, and the fake byte-length signature check was removed. The trust-anchor decision is now recorded: RFC-0968 §28 amendments 30 and 31 resolve the active governance set from chain state through GovernanceRegistry (active_set_digest + per-signer lookup_at_snapshot) and define quorum as exactly GOVERNANCE_QUORUM distinct verified active signers. Remaining work is the clean-break implementation of that surface."
metadata:
  node_type: mission
  type: specification
  created: 2026-10-12T00:00:00.000Z
  v: "1.1"
  depends_on:
    - RFC-0968
---

# Mission `0968-c-governance-proof-verification`

> **Numbered `0968-c`, not `0968-b`.** `0968-b` is
> `0968-b-marketplace-integration` — archived, completed, and referenced from
> RFC-0968 and a dozen other mission files. An earlier draft of this filing
> took `0968-b` and collided with it. The collision was found by a comment in
> `parity_daemon.rs` that cites "mission 0968-b retirement declaration", which
> turns out to be a _different_ retirement: the legacy-store retirement gate
> owned by `0968-b-marketplace-integration`, not recorder retirement.

> **OPEN — the trust-anchor decision is recorded, implementation remains.**
> RFC-0968 §28 amendments 30 and 31 resolve the active set from chain state
> through `GovernanceRegistry` (`active_set_digest` + per-signer
> `lookup_at_snapshot`) and define quorum as exactly `GOVERNANCE_QUORUM`
> distinct verified active signers. The reasoning is in
> `docs/05-process/2026-12-20-governance-proof-design-decisions.md` and the
> feasibility analysis in
> `docs/research/2026-12-20-governance-active-set-trust-anchor.md`.
> The signature and quorum-distinctness halves are implemented on all three
> governance paths; the registry-backed set digest and verified-signer quorum
> are the open implementation.

## Status

Open (2026-12-20) — blocked no longer; RFC-0968 §28 amendments 30 and 31
specify the trust anchor and quorum surface, and the implementation is the
remaining work.

## The gap, as found

**This section is the original finding, kept as written before the fixes
landed. Several rows are no longer true and are marked.** See the Slashing
section below and Decisions made (2026-12-20).

`stub_verify_proof_shape` was the only governance check on the retirement
path. Both stores called it and nothing else, in
`declare_retirement_eligible` (`store/memory.rs` and `store/stoolap.rs`).
Measured, not assumed.

| Check                                        | What it actually did                        | Forgeable? | Now                        |
| -------------------------------------------- | ------------------------------------------- | ---------- | -------------------------- |
| snapshot freshness                           | caller sets `finalized_at_unix`             | yes        | still                      |
| `governance_set_hash` equals the claim       | compares two fields the caller supplies     | yes        | still                      |
| quorum ≥ `GOVERNANCE_QUORUM`                 | `self.members.len()` — no distinctness      | yes        | **fixed**                  |
| signature ≥ `MIN_RETIREMENT_SIGNATURE_BYTES` | `proof.signature.len()`, bytes never parsed | yes        | **removed**                |
| —                                            | —                                           | —          | **signature now verified** |

`quorum_count` was `self.members.len() as u32` in `auth.rs`
§GovernanceSnapshot, while the module doc claimed "≥ 3 **distinct** members".
It did not check distinctness, so `[x; 3]` satisfied it. It has since been
superseded by `GovernanceSnapshot::meets_quorum`, which does.

A caller who could reach this function could obtain
`RetirementEligibility { eligible: true }` without holding a governance key:
a fresh timestamp, a set hash matching itself, three members, and 96 bytes of
anything. That is no longer reachable — the stores verify the signature
first.

## The larger half: the set-hash check is hollow on every path

The checks above are not unique to retirement. `verify_governance_suspension`
runs the identical three, in `store/memory.rs` and `store/stoolap.rs`:

| Check                            | On the suspension and slash path           | Now       |
| -------------------------------- | ------------------------------------------ | --------- |
| snapshot freshness               | same — the caller sets `finalized_at_unix` | still     |
| `governance_set_hash` comparison | same — `snapshot` vs `auth`, both supplied | still     |
| quorum ≥ `GOVERNANCE_QUORUM`     | same — `members.len()`                     | **fixed** |
| signature verified               | only on suspension; slash verified nothing | **fixed** |

So the correct reading is narrower and more alarming than "retirement skips
verification":

- **Signature verification** was present on suspension only. Slash and
  retirement verified nothing; both now do, and each has mutation-verified
  negative tests.
- **Quorum distinctness** is now enforced everywhere. **Set-hash verification
  remains absent everywhere** — it is a statement about the shape of
  caller-supplied data, and it is not load
  bearing on any path.

That matters because RFC-0968 presents the governance-set hash as the
mechanism that **closes the single-key-compromise attack**, "binding the
proof to a governance-set hash that itself requires quorum agreement to
mutate". Neither half of that sentence is implemented: there is no registry
lookup, and there is no agreement — `members` is a vector of bare 32-byte
values with no signature attached to any of them.

The practical consequence on the suspension and slash paths is bounded: a
caller still needs a valid governance key, so a single compromised officer
key can act alone and the quorum check does not make it harder. The check
reports `GovernanceQuorumNotMet` as though it were a real threshold, so an
operator reading the error would believe a quorum had been assessed.

## Why this is an outlier, not a missing subsystem

The same crate already verifies this class of record properly, on the paths
that suspend and slash a recorder:

- `auth::verify_governance_signature` (the suspension digest helper) and
  `GovernanceProof::verify_signature` (the slash and retirement proof
  verifier) share `dispatch_governance_check` as the algorithm-dispatch
  choke point. RFC-0968 §28 amendment 31 replaces the suspension-specific
  helper with the message-level
  `verify_governance_signature(algorithm_id, pubkey, message, signature)`
  under the clean break.
- `store/memory.rs` and `store/stoolap.rs` call `verify_governance_signature`
  on the suspension path and `GovernanceProof::verify_signature` on the slash
  and retirement paths, each under the record's algorithm id.
- The `ReputationStore` trait documents `verify_governance_suspension` as
  validating freshness, quorum, and the signature through those helpers.
- A test asserts both store sources read `&auth.governance_algorithm_id,`,
  because a store that assumed Ed25519 instead of reading the record would
  verify under the wrong key.

`declare_retirement_eligible` verifies the proof signature on both stores
through `GovernanceProof::verify_signature`; what remains open on every
recorder governance path is the registry active-set digest and the
verified-signer quorum (RFC-0968 §28 amendments 30 and 31).

## Why it is not a one-line fix

The verifier takes the algorithm as an argument, deliberately: the algorithm
travels **on the record**, so no call site can silently fall back to Ed25519.
`SuspensionAuth` carries `governance_algorithm_id`.

**As filed, `GovernanceProof` carried no algorithm field.** So retirement
could not call the verifier — not because the plumbing was missing, but
because the record did not carry the one thing the verifier needed. Two
shapes were available and both were decisions, not edits:

1. Add a `governance_algorithm_id` to `GovernanceProof`, making it
   self-describing like `SuspensionAuth`. This changes a serialized record.
2. Retire through `SuspensionAuth` instead of `GovernanceProof`, unifying on
   the already-verified type and deleting the duplicate.

That is why the mission was deferred rather than implemented when this finding
was filed; the deferral is superseded by the Decisions made (2026-12-20)
section. Shape (1) landed: `GovernanceProof` now carries
`governance_algorithm_id` (see the Slashing section below). Note also that
`GovernanceProof::signature` claimed "every store implementation delegates
to" the verifier. That was false when filed; the suspension, slash and
retirement paths now all verify through the shared dispatch.

## What RFC-0968 additionally requires, and what is absent

`GovernanceProof` carries `governance_set_hash`, and as filed RFC-0968 stated
the implementation **MUST** verify that hash against
`GovernanceRegistry::lookup_at_snapshot`'s active-set digest; §28 amendment 30
resolves it as `GovernanceRegistry::active_set_digest(&snapshot)` with each
signer checked through `lookup_at_snapshot`, presenting that lookup as the fix
for the single-key-compromise attack.

No reputation `GovernanceRegistry` trait and no `lookup_at_snapshot` exist in
`crates/octo-reputation`; the only `GovernanceRegistry` in the tree is the
unrelated `pub struct GovernanceRegistry` in
`crates/octo-coordinator-types/src/governance.rs`. The implementation compares the hash against the proof's own claim
instead, which is the check the registry lookup exists to replace. This half
needed a decision; it is resolved in Decisions made (2026-12-20) and amended
into RFC-0968 §28 amendments 30 and 31, while the implementation remains
open.

Note that the signature field is `signature: Vec<u8>`, not the `[u8; 64]`
RFC-0968 originally specified. That widening was deliberate (mission 0009-cd,
so the record names its algorithm rather than silently deciding it) and is
**not** part of this filing.

## A shape inconsistency worth recording separately

`MIN_RETIREMENT_SIGNATURE_BYTES = 96`, documented as "3 × 32-byte sigs, the
conventional compact ed25519-packing for a 3-sig governance proof". But
`GovernanceProof` carried a **single** `signature: Vec<u8>`, not three
signers, and single-signature algorithms in this tree do not all produce 96
bytes. The threshold and the struct described different proof shapes. This
was resolved by removing the constant; the proof signature is now verified
rather than length-checked, and amendment 31 specifies the `signers` vector
for the open implementation.

## Why the deferral label is not sufficient on its own

At filing the deferral was honest and correctly cited — the docs said real
signature verification was deferred, and `store/memory.rs` said so at the
call site. That signature verification is now implemented; the problem
recorded here was narrower: **the docs also described the stub as checking
more than it did**, in three places.

- "a fresh governance snapshot with quorum ≥ `GOVERNANCE_QUORUM` and a
  **non-trivial signature set**" — the signature set is never parsed.
- "quorum (≥ 3 **distinct** members)" — distinctness is never checked.
- The set-hash check reads as verification and is self-consistency.

An error variant named `ReputationError::GovernanceQuorumNotMet`, next to a
field called `governance_set_hash`, on a struct called `GovernanceProof`, is
enough that a reader concludes a signature was checked. That conclusion is
false, and it is only visible by reading the body.

Those three claims are corrected in the module and function docs as part of
this filing. A fourth, on `GovernanceProof::signature`, claimed the
verifier is one "every store implementation delegates to" — it is corrected
in §Why it is not a one-line fix. What remained was the verification itself;
it is now implemented on all three paths, and the registry digest and
verified-signer quorum remain open.

## A fourth site: the legacy-store retirement gate

`parity_daemon.rs` documents its gate as four items, the second being an
operator-supplied `GovernanceProof` confirming the elapsed window. That gate
belongs to `0968-b-marketplace-integration`, which is **archived as
completed**.

`ParityDaemonState::retirement_eligible(&self, required, threshold)` takes no
proof and decides on bucket counts alone. Its own test,
`twenty_four_passing_buckets_unlock_retirement`, asserts retirement unlocks
after 24 passing buckets with no authorisation involved.

So the completed mission's gate documents an authorisation requirement the
shipped code does not carry. The two halves connect: `declare_retirement_eligible`
is where such a proof is checked; it now verifies the proof signature
(`GovernanceProof::verify_signature`) but does not yet check the governance
set against the registry (RFC-0968 §28 amendments 30 and 31, open).

The parity daemon's doc is corrected to state that split. This is noted
rather than filed separately because it is the same missing
governance-set verification, reached from a different direction, and
splitting it would give the same finding two homes.

## Slashing did not verify at all — now fixed

An earlier version of this filing stated that signature verification was
"real on suspension and slash". **That was wrong for slash**, and the error is
worth recording because the reasoning behind it was plausible.

`verify_governance_suspension` takes a `SuspensionAuth` and calls
`verify_governance_signature`. `slash_recorder` takes a **`GovernanceProof`** —
a different record — and verified nothing. Both stores then ran
`UPDATE reputation_recorders SET slashed = 1`. Measured, not inferred: the
fixture that demonstrated it built a proof with `governance_pubkey:
vec![1u8; 32]` and `signature: vec![0u8; 96]`, the latter commented "stub for
integration test", and the test asserting that the slash persisted **passed**.

So a caller holding no key could slash any registered recorder. Everything
checked ahead of the `UPDATE` — freshness, the set-hash equality, the member
count, three slash fields — describes caller-supplied data.

Guard C-4 was supposed to prevent exactly this. It scanned only
`verify_governance_suspension` while its own failure message claimed to stop
"a caller slashing an arbitrary recorder". Verifying one governance entry
point and assuming the other is the drift that guard exists to prevent, and
it now scans both.

`GovernanceProof` gained `governance_algorithm_id` so it can be dispatched at
all, `slash_recorder` takes `now_unix` like every other method on the trait
(the slash preimage signs the timestamp, so a store reading its own clock
could not verify anything), and both stores verify before touching the row.
Three negative tests cover it, mutation-verified: deleting the check turns
all three red.

## Decisions made (2026-12-20)

Resolved by `docs/05-process/2026-12-20-governance-proof-design-decisions.md`
and amended into RFC-0968 §28 as amendments 30 and 31:

1. **Where the active governance set comes from: chain state through
   `GovernanceRegistry`.** `GovernanceSnapshot` is the chain-point identifier
   `{ block_height, epoch, finalized_at_unix }` (matching RFC-0955);
   `GovernanceRegistry` gains `active_set_digest(&snapshot)`; the proof's
   `governance_set_hash` MUST equal it. Every recorder governance path takes
   `&dyn GovernanceRegistry`.
2. **Quorum means exactly `GOVERNANCE_QUORUM` distinct verified active
   signers.** `GovernanceProof` converges on the RFC-0955
   `GovernanceSigner { pubkey, signature }` shape; each signer MUST be active
   at the snapshot via `lookup_at_snapshot` and each signature MUST verify over
   the action digest under the record's `governance_algorithm_id`.
3. **The hollow quorum check is removed.** `GovernanceQuorumNotMet` is returned
   only for a failed verified quorum; a count of unattached member bytes is not
   kept as a signal.

## Scope

### In Scope

- A decision on the source of the active governance set.
- Retirement verifying the proof signature through the shared algorithm
  dispatch (`GovernanceProof::verify_signature` → `dispatch_governance_check`),
  as the suspension and slash paths do; amendment 31 replaces the
  suspension-specific helper with the message-level
  `verify_governance_signature`.
- A quorum definition that counts distinct, verified signers.
- Resolving `MIN_RETIREMENT_SIGNATURE_BYTES` against the actual signature
  shape once signatures are parsed.
- A mutation-checked test: a proof signed by the wrong key must be refused,
  and restoring the length-only check must turn that test red.

### Out of Scope

- `validate_evidence` and the parity and bucket rules, a separate gate.
- The Stoolap backend's unimplemented dispatch, which already errors.
- Re-implementing the signature-verification mechanics on suspension and slash;
  those already verify the proof signature. Their governance-set digest and
  verified-signer quorum are **in scope** under RFC-0968 §28 amendments 30 and
  31: both paths compared the snapshot's `governance_set_hash` against the
  proof's own claim — two fields the caller fills in together — and
  `governance_set_hash`, the canonical order-independent derivation of the
  member list, had been in `auth.rs` with a test for its properties and called
  from nowhere but that test. A proof could claim one set hash while shipping
  members that hashed to another, and pass. See the set-hash row below.

## Acceptance Criteria

- [x] Retirement carries the algorithm it will be verified under.
- [x] `declare_retirement_eligible` verifies the proof signature on both store
      implementations.
- [x] A proof signed by the wrong key is refused, mutation-checked against the
      check it replaces. **Satisfied on both paths** — three tests each for
      `slash_recorder` and retirement, every one mutation-verified red.
- [x] `MIN_RETIREMENT_SIGNATURE_BYTES` resolved against the real signature
      shape. It is **removed**: the constant described a 3-sig packing that
      `GovernanceProof`, carrying a single signature, could never produce, so
      it rejected every genuine proof while accepting any long enough run of
      zeros.
- [ ] The active governance set is resolved from chain state through
      `GovernanceRegistry` (`active_set_digest(&snapshot)` plus per-signer
      `lookup_at_snapshot`) rather than from the proof (RFC-0968 §28 amendment
      30). **Design resolved 2026-12-20; implementation open.**
- [x] Quorum distinctness (interim). **Done:** `GovernanceSnapshot::meets_quorum`
      enforces distinct members on every recorder path, mutation-verified.
      Distinctness is still not verification — no member is shown to have
      signed anything.
- [ ] Quorum counts exactly `GOVERNANCE_QUORUM` distinct **verified active
      signers** (RFC-0968 §28 amendment 31), not distinct member entries.
      `GovernanceProof` carries `signers: Vec<GovernanceSigner>` with
      `GovernanceSigner { pubkey, signature }`, each signer active at the
      snapshot and each signature verified over the action digest under the
      record's `governance_algorithm_id`. **Design resolved 2026-12-20;
      implementation open.**
- [x] The claimed set hash is internally consistent with the members actually
      shipped. **Done (interim):** `GovernanceSnapshot::set_hash_matches_members`,
      wired into every verification site, mutation-verified on all three paths
      (suspension, slash, retirement). A proof claiming one set hash while
      carrying a different — still distinct, still quorum-sized — member set is
      refused.
      The five sites had drifted apart and each caught only half of the
      disagreement, so each site's tests passed while the other half was open.
      They now share one implementation,
      `auth::verify_governance_snapshot`, alongside the existing shared
      `verify_governance_signature`.
- [ ] The claimed set hash equals `GovernanceRegistry::active_set_digest` at
      the snapshot (RFC-0968 §28 amendment 30). A mismatch returns
      `GovernanceSetHashMismatch`; a registry failure propagates as
      `GovernanceRegistryError`. Every path that verifies a `GovernanceProof`
      (`verify_governance_suspension`, `register_recorder`, `slash_recorder`,
      `declare_retirement_eligible`) takes `&dyn GovernanceRegistry`;
      `ResumeProof` and `AttestorAuth` remain separate single-signer types.
      **Design resolved 2026-12-20; implementation open.**
- [ ] The single `governance_pubkey` + `signature` fields and the bare
      caller-supplied `members` list are removed (clean break), and
      `GovernanceQuorumNotMet` is returned only for a failed verified quorum.
      **Design resolved 2026-12-20; implementation open.**
- [ ] Negative tests, mutation-checked: a wrong-key signer, a duplicate
      signer, an inactive signer, a mismatched active-set digest, and a
      signature verified under the wrong algorithm are refused on all three
      paths.
- [x] The five sites stay wired to the shared check. **Guarded**, and the guard
      is derived from the source rather than a list: any function that verifies
      a governance signature must reach
      `auth::verify_governance_snapshot`, directly or through one unambiguous
      delegation. Pairing it with the existing signature guard makes the pair
      complete by construction — a new governance entry point cannot reach
      green with only one half.
      Mutation-verified three ways: dropping a call from a store site, gutting
      the delegated retirement check, and both stores intact.
      The helper's own behaviour is **not** covered by that guard — gutting it
      leaves every call site in place — and is held instead by the three
      octo-reputation tests, confirmed red against that mutation.
- [x] No doc claims a check the code does not perform. **Satisfied for the
      overstatements found, and deliberately not guarded** — a guard over a
      fixed list of already-corrected phrases is a census, not a check. The
      stale module-header and trait docs were corrected again on 2026-12-20
      when the trust-anchor decision landed.

## What must not happen

**Do not close this by renaming.** `stub_verify_proof_shape` is honestly named
today and stays that way until it verifies something. Renaming it to something
authoritative would make the gap harder to find, not closed.

**Do not treat "the fields are all populated" as authorization.** Every
current check is a statement about the shape of caller-supplied data. That
category of check cannot become authorization by being tightened; only
verification against something the caller does not control can do that.

**Do not build a second verifier.** `verify_governance_signature` is the
choke point the trait names. Retirement should join it, not grow its own.
