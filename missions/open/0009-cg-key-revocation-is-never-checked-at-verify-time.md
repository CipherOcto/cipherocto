---
name: 0009-cg-key-revocation-is-never-checked-at-verify-time
description: RFC-0009 AC#14 requires a verifier to perform both revocation gates and fail closed on an unavailable or stale snapshot. VerificationMethod::revoked_at exists and is_revoked reads it, but no production path calls is_revoked. The enforcement AC#14 asks for does not exist, so its two named gates have nothing to assert against.
metadata:
  node_type: mission
  type: implementation
  created: 2026-10-12T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0009
    - 0009-ce-a-type-alias-hides-the-same-pin
---

# Mission `0009-cg-key-revocation-is-never-checked-at-verify-time`

## Status

Open. Filed from measured evidence, not from a failing test.

## The finding

AC#14 requires that:

> A verifier MUST perform both revocation gates — key-level
> (`VerificationMethod.revoked_at`) and identity-scoped — fail closed on an
> unavailable or stale snapshot.

Measured across the workspace:

| Claim                                   | State                                |
| --------------------------------------- | ------------------------------------ |
| `VerificationMethod::revoked_at`        | exists, initialised to `None`        |
| `VerificationMethod::is_revoked()`      | exists, reads that field             |
| Production call sites of `is_revoked()` | **none — every call site is a test** |

Every other `revoked_at` in the tree belongs to a different subsystem:
`revoked_at_unix` in the runtime session-revocation store and in the policy
registry. Neither has anything to do with key revocation.

So the revocation **flag** is modelled and readable, and the revocation **gate**
AC#14 asks a verifier to perform does not exist.

### A verifier now exists. It does not close this.

`ProductionCapabilityVerifier` landed in `quota-router-core` after this mission
was filed, and it is worth being precise about what that did and did not do,
because the two are easy to confuse.

**There are three distinct revocation concepts in this workspace, not two.**

| Concept                      | Where it lives                        | Enforced in production?                                |
| ---------------------------- | ------------------------------------- | ------------------------------------------------------ |
| Capability-holder revocation | `HolderRecord.revoked_at_millis_unix` | **yes** — `lookup_active` in `verify_with_resolve`     |
| Per-key revocation (AC#14)   | `VerificationMethod.revoked_at`       | **no** — `is_revoked()` still has no production caller |
| Identity-scoped revocation   | `octo-ident` registry                 | **no** — same gap, second half of AC#14                |

The verifier enforces the **first**. That is real progress against the class of
problem, and it is mutation-verified — `a_revoked_holder_is_refused` fails if the
active check is disabled, and only that test fails.

But AC#14 names the **second and third**. Those remain exactly as they were:
`is_revoked()` still has no production caller, and nothing in any verification
path reads `VerificationMethod.revoked_at`. Checked rather than assumed — the
verifier's source contains no reference to `is_revoked`, `VerificationMethod`, or
`revoked_at` at all.

So this mission stays open in full, and the one-line status change is: _a
production capability verifier exists, and it enforces the holder gate only._
Recording it as closed would be claiming a neighbour's fix.

## SCOPED 2026-12-06 — what a key-level gate would need, and why it is not implementable yet

Four measurements, each taken against the tree rather than inferred, sharpen this
mission's premise. **Two of them weaken it and one makes it worse.**

**1. The verifier exists, and its dependency claim is now partly lifted.** The
mission's Dependencies section says "a production verification path must exist
first" and that "nothing is checked, including the signature". A
`ProductionCapabilityVerifier` now exists in `quota-router-core` and runs the
full `verify_with_resolve` pipeline. What it does **not** have is any source of
DID documents: its `VerifyContext` carries a clock and a holder registry, and
nothing else.

**2. The types are reachable — the blocker is not a dependency.** `quota-router-core`
already depends on `octo-ident`, so `DidDocument`, `VerificationMethod` and
`DidRegistry` can be named from the ingress crate today. Adding a gate is not
blocked by a missing edge.

**3. No production path publishes a verification method, so a fail-closed gate
would refuse everything.** Every `VerificationMethod::ed25519(..)` construction in
the tree is a test or a test helper. A gate that requires the signing key to be an
**unrevoked** verification method of the holder's document therefore has no method
to find, and a gate that fails closed on "no document" or "no matching method"
refuses **every** capability. That is the correct behaviour for a verifier and the
wrong state for a deployment — the same shape the verifier's own module comment
records for ask-unbound tokens. **Which of those two wins is a policy decision an
RFC has to make, not a detail an implementation can choose.**

**4. The mechanism that already refuses a revoked method has no production
caller.** `ReferenceDispatcher::check_key_binding` refuses a revoked verification
method, a key absent from the document, and an identity with no document — but
`with_key_registry` is called **only from tests** (`dispatch.rs`'s own test helper
and `tv_0979_operational_key_rotation`). So the tree has the refusal and does not
wire it, which is a stronger statement than "the gate does not exist".

**And AC#14's stale half has no substrate to stand on.** `VerificationMethod`'s own
doc says the `revoked_at` **unit is not defined** and that the field's only
supported use is `is_revoked()` — _whether_ a key is revoked, not _when_. A
"stale revocation snapshot" cannot be evaluated against a timestamp whose unit is
unspecified, and a DID registry has no version or staleness notion at all (the
holder registry's freshness work needed RFC-0977's F7 and a composition root to
get one). **So `stale_revocation_snapshot_is_rejected` is not merely unwritable
today — it names a concept no type in the tree carries.**

**What this means for the acceptance criteria.** The key-level and identity-scoped
gates are implementable **only after** an RFC decides what an absent document and
an absent matching method mean, and the stale half needs a staleness concept that
does not exist. This mission stays open, and the reason is now precise rather than
"the verifier does not exist".

## Why this is filed rather than closed

This is not a missing test for a missing feature. The data model exists and looks
right. What is absent is the enforcement — which is the part AC#14 is about.

The two named gates, `revoked_identity_replay_rejected` and
`stale_revocation_snapshot_is_rejected`, are consequently **unwritable as
specified**: there is nothing to assert against. The two available moves are to
invent the verifier — inventing the thing under test — or to assert only that
`is_revoked()` returns true after setting `revoked_at`, which tests the data
model rather than the criterion and would read as evidence for a gate that was
never built.

## Related, deliberately not folded in

AC#14's third gate, `compromised_key_revoked_without_identity_revocation`, is
named by the RFC **precisely so the gap stays visible** — it states the check is
"not yet enforced on the ZK path" because RFC-0958 still resolves the DID
in-circuit. That is an honest declared gap, not drift, and this mission does not
claim it.

## Acceptance Criteria

- [ ] A verifier path exists that performs the key-level revocation gate before accepting a capability or holder signature.
- [ ] The identity-scoped gate exists, per AC#14's second half.
- [ ] A stale revocation snapshot is refused rather than treated as "not revoked".
- [ ] An unavailable snapshot is refused rather than treated as "not revoked".
- [ ] `revoked_identity_replay_rejected` exists and is mutation-verified: revoking the identity turns it red.
- [ ] `stale_revocation_snapshot_is_rejected` exists and is mutation-verified: serving a stale snapshot turns it red.

## What must not happen

A test asserting only that setting `revoked_at` makes `is_revoked()` return
true. That exercises the accessor and nothing else, and it would make AC#14 read
as covered.

## Dependencies

- **A production verification path must exist first.** Measured while filing
  `0009-cj`: the revocation flag has no verifier to add it to. There is no
  production implementation of the ingress `CapabilityVerifier` trait, no
  production caller of `verify_with_resolve`, and no production caller of
  `CapabilityToken::redeem`. This mission's premise — that revocation is modelled
  but unchecked — is true and narrower than it first reads: nothing is checked,
  including the signature. See §The root cause under four of the five missions in
  mission `0009-ce`.
- Mission `0009-ce-a-type-alias-hides-the-same-pin` (recorded the finding)
- RFC-0009 AC#14
- RFC-0958 §Verification
