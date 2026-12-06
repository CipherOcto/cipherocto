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
3. Settle RFC-0862's transport-key scope.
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
