---
name: a-revocation-row-is-not-bound-to-the-writers-session
description: "RFC-0957-A2's D1, D10 and R17 record the amendment's most serious open gap: a revocation row is not bound to the writer's session, so any mission member able to relay for a writer may be able to forge a revocation. Closing it needs an amendment to RFC-0978, which forbids minting new key material and whose R19 binds an epoch to the establishing peer rather than the writer, and to RFC-0862, whose transport-key scope is unsettled. Created by RFC-0957-A2's Condition 2a."
metadata:
  node_type: mission
  type: specification
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
    - RFC-0978
    - RFC-0862
---

# Mission `a-revocation-row-is-not-bound-to-the-writers-session` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2a** when that RFC was accepted on
2026-12-06. This is RFC-0957-A2's most serious open gap, and it is **not** a
change to that amendment — it is an amendment to two Accepted RFCs.

## The gap

RFC-0957-A2's D1 is the amendment's sole anti-forgery bound, and it is
**partial**. The peer checks the signature and never re-derives the authority, so
a self-signed record verifies and can name any DID. What is supposed to bound
that is that only the writer writes rows — and the substrate does not guarantee
it:

- **RFC-0978's Rule R15** permits an entry integrity check "bound to the
  **peer's** session key". A check bound to a peer's key lets a peer that can
  relay for a writer install a revocation row as that writer's fact.
- **RFC-0978's Rule R24** binds an epoch to the peer that established it and
  refuses entries from another peer — but chain relay is a supported topology, so
  the establishing peer need not be the writer.
- **RFC-0978's Rule R19** binds an epoch to "the **peer** that established that
  writer", and the first peer to deliver a writer's entries is the one that
  establishes it. Under relay that is not the writer.
- **RFC-0862's transport key** is described as per-mission in one place and
  per-peer in another, so the key's scope is itself unsettled.

**R17 states the requirement the substrate does not meet:** a peer MUST accept a
revocation event row only from a session bound to the **writer** for that epoch,
and the entry's integrity check MUST be bound to the **writer's** key.

D10 follows from it: attribution is a claim about the row's writer, not about the
DID it names, so a verified attribution inherits D1's open gap.

## Scoped against the tree — four things the mission's own reasoning gets wrong or leaves soft

**1. All four RFC-0978 premises are verified verbatim, and none is overstated.**
R15 (`0978-the-replicated-apply-contract.md:463`) permits "a keyed MAC, or a hash
bound to the **peer's** session key". R19 (`:477`) binds an applied entry to
"the **authenticated session's peer identity**". The no-new-secret-material
constraint is at `:1020`. R24 (`:482`) is quoted correctly.

**2. R24's relay exception is NARROWER than this mission says, and the forgery
path is epoch ESTABLISHMENT, not relay.** R24 permits an entry from a
non-establishing peer only "**unless the entry carries the same content as one
already applied for that epoch**". A relaying peer therefore cannot inject
_new_ content under another peer's epoch — it can only re-send what the reader
already holds.

The exposure is the other half: **the peer that first delivers a writer's
entries is the one that establishes it**. `octo-sync/src/session.rs` states
exactly that, and the binding is **enforced rather than merely required** —
`tv_0978_30_an_entry_from_another_peer_is_refused` refuses an entry from a peer
that did not establish the writer, and
`tv_0978_31_a_relay_of_the_same_entry_is_allowed` shows a relay of the same
content is not a forgery. An establishing peer can install arbitrary entries as
that writer's facts, because R24 checks only that the delivering peer owns the
epoch. **So the threat is not "any mission member able to relay for a writer";
it is "any mission member able to reach the reader first".** That is a sharper
statement, and it changes what an amendment has to prevent: not relay forgery,
but a non-writer establishing a writer's epoch.

**An earlier version of this finding attributed that sentence to RFC-0978's
closure note at `:2318`, and that line holds no such sentence** — line 2318 of
that file is inside the R6 row of its landed-requirements table. The claim
stands on `session.rs` and on the two executed vectors, and the attribution is
corrected so nobody re-cites a line that does not say it.

**3. RFC-0862's key scope is not merely unsettled — one of its two statements is
false, and the contradiction is checkable.** `:303` gives the derivation
`HKDF-BLAKE3(mission_root_key, "sync:v1", mission_id)` and says "**Per-mission,
not per-message**". **That formula has no peer input**, and the Appendix B key
hierarchy diagram at `:1260-1262` repeats it. But `:408` says the transport key
"is derived **per-peer per-mission**", and `:381`'s state machine says "Derive
`transport_keys_root` **for this peer**". **The stated derivation cannot produce
a per-peer key.** A mission that must amend this RFC has to fix the formula or
the prose, and which one is wrong decides the security property.

**3a. SETTLED AGAINST THE CODE 2026-12-06 — the implementation is per-mission, and
RFC-0862 now says so without deciding which side is normative.** `MissionKeyRing::derive`
in `octo-sync/src/keyring.rs` calls
`hkdf_blake3(b"sync:v1", mission_root_key, &mission_id, &mut okm)` — **no peer
input** — and `DatabaseSyncAdapter::set_integrity_key(key)` takes **one** key for
every peer, so the entry-integrity check is bound to a mission-wide key and not to
a peer's. The state machine's `transport_keys_root` **for this peer** names a root
no code derives. **What is per-peer is the HMAC's message, not its key**:
`summary_hmac` computes `HMAC-BLAKE3(transport_key, summary_body || node_id)`, so a
summary cannot be replayed as another node's while the key authenticates mission
membership. RFC-0862 carries the correction as v1.20.1, and it deliberately does
**not** resolve which side is normative — correcting the prose to per-mission would
encode the security property this mission exists to decide. The gate
`the_transport_key_is_per_mission_and_not_per_node` pins the implemented fact in
code: two nodes of one mission derive the **same** transport key, and a different
mission derives a different one. It was mutation-checked — making the derivation
ignore the mission id fails it, along with the two gates that already covered the
derivation. The per-node half of the HMAC is already pinned by
`summary_hmac_binds_node_id` and `summary_hmac_is_deterministic`.

**4. This sharpens what R17 needs, and it is worse than "new key material".**
If the transport key is **per-mission**, a check bound to it authenticates only
mission membership — every member can produce it. If it is **per-peer**, it
authenticates the peer, which under relay is not the writer. **Either way the
transport key is not a writer key**, so R17's "bound to the **writer's** key"
cannot be satisfied by anything the current hierarchy defines. That is the real
shape of the blocker, and it is why RFC-0978's no-new-secret-material constraint
is not a technicality to be waived but the actual gap: **the hierarchy has no
writer-scoped key to bind to.**

**4a. The first branch is now the implemented one, and the peer binding is a
separate check rather than part of the MAC (2026-12-06).** Item 3a settles that
the key is per-mission, so a check bound to it authenticates mission membership
and every member can produce it. The peer is bound **separately**, by state rather
than by cryptography: `apply_wal_entry_from(&peer, entry)` keys the reader's window
by the writer's epoch **and** the peer that established it, and the adapter's
`set_integrity_key` takes no peer at all. So the two properties this mission has to
weigh are independent — **who could have produced the MAC** (any mission member)
and **whose epoch the row was applied under** (the establishing peer, which under
relay need not be the writer) — and neither is the writer.

## Why this needs an amendment, not a fix

RFC-0978 states as a constraint that **"No new secret material is minted. R15's
keyed check uses the session key the transport already holds; the contract
requires the substrate to use a key that exists, not to create one."** A check
bound to the **writer's** key is new key material, so R17 cannot be satisfied
inside RFC-0978 as accepted. The landed check uses the transport's session key.

So this mission must amend **RFC-0978** — its no-new-secret-material constraint
and its R19 binding — and **RFC-0862**, to settle whether the transport key is
per-mission or per-peer. A writer-bound check has to say which.

## What this mission must do

1. Amend RFC-0978 so a writer-bound integrity check is admissible, and state what
   key material it may use and where that key comes from.
2. Amend RFC-0978's R19 so the binding can name the **writer** rather than only
   the establishing peer, and say what happens under relay.
3. Settle RFC-0862's transport-key scope. **Partly discharged 2026-12-06:** the
   contradiction is verified against the code and RFC-0862 now records the
   implemented fact (v1.20.1). What remains is the **normative** decision — whether
   the hierarchy should be per-mission or per-peer — which decides whether R17 can
   be satisfied at all.
4. Re-state R17 against the amended substrate, and discharge D1 and D10.

## Acceptance

- A peer refuses a revocation event row that arrives on a session not bound to the
  writer for that epoch.
- The entry's integrity check is bound to the writer's key, not the relaying
  peer's.
- RFC-0978 and RFC-0862 carry the amendments, with version-history rows.
- D1, D10 and R17 are discharged, or re-recorded with the remaining exposure
  stated.
- AC9 is checked.

## References

- RFC-0957-A2 §3.4 (R17), §3.5 (R20), §4 (D1, D10), §5 (AC9), §10 Condition 2a
- RFC-0978 — R15, R19, R24, and its no-new-secret-material constraint
- RFC-0862 — the transport key whose scope is unsettled
