---
name: nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever
description: "RFC-0957-A2's D6 and D8 are open gaps the accepted amendment records rather than argues away. Nothing bounds the number of distinct capabilities revoked, the per-peer rate or the record size, so a peer's registry grows without limit and G1's 30-second convergence metric stops being falsifiable. Separately, the revoker's key travels in the record and is never rotated out, so a stolen revoker key revokes forever with no revocation-of-a-revocation path. Created by RFC-0957-A2's Condition 2."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
---

# Mission `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2** when that RFC was accepted on
2026-12-06. D6 and D8 are both recorded as open gaps with no defence today.

## The gap

Two separate exposures, both recorded as open because a bound nobody has
specified is not a bound.

**D6 — growth.** Nothing bounds the number of **distinct** capabilities revoked,
the per-peer rate, or the record size. A peer's registry therefore grows without
limit, and RFC-0957-A1's G1 metric — convergence within 30 seconds — stops being
falsifiable while growth is unbounded, because a peer that cannot keep up cannot
be distinguished from a peer that is not converging.

The per-capability half is **CONFIRMED as of 2026-12-06**, and this mission no
longer needs to wait on the sibling mission to bound anything. The sibling's
substrate probe (`crates/octo-ident-storage/tests/substrate_uniqueness_behaviour.rs`,
run against the real DDL on the pinned engine) established that the unique index
on `cap_root_hash` **does** refuse a second row, with a structured
`UniqueConstraint` error naming the index. **So one row per capability is
substrate-enforced, and a single capability cannot be flooded.**

What that probe also found is the opposite problem on the _other_ key: a
**PRIMARY KEY collision on `event_id` is not reported at all** and writes a
second row. That does not reopen the per-capability bound — the unique index
still holds it — but the primary key enforces nothing, so **RFC-0957-A2's R11
holds through a different constraint than R11 names**: the content address
covers `cap_root_hash`, so two rows can share an `event_id` only if they also
share a `cap_root_hash`, which the unique index refuses.

**D8 — key rotation.** The revoker's public key travels in the record and is
never rotated out. Terminality means a fraudulent revocation cannot be reversed,
so a stolen revoker key revokes forever. There is no rotation path and no
revocation-of-a-revocation path.

## Scoped against the tree — three things the RFC does not say

**1. A growth bound can only be an ADMISSION control, because retention is
forbidden.** `v002__create_revocation_events.sql` declares `event_id` as the
primary key and `CREATE UNIQUE INDEX idx_unique_revocation_cap ON
revocation_events(cap_root_hash)` — both are **per-capability** constraints, and
neither bounds the number of **distinct** capabilities. There is no row cap and
no rate limit anywhere in `holder_registry.rs`. So D6's "distinct capabilities"
half has no bound of any kind today, in the schema or in the writer.

The table is `APPEND ONLY`, and RFC-0978's R12 makes the substrate refuse
`DELETE`, `TRUNCATE` and `DROP` against it. **So a bound cannot be implemented
as retention, pruning or expiry** — every one of those is a deletion the
substrate refuses, and R13a forbids it independently. The only place a growth
bound can live is **admission**: refusing to write a new revocation once a limit
is reached.

**That has an availability cost the mission must state rather than assume away.**
A revocation that is refused at admission is a capability that stays **active**.
Refusing the hundred-thousandth revocation to bound the table means a genuine
revocation is denied. So the bound is a trade between an unbounded table and a
denial-of-revocation, and which side wins is a policy question — not something
this mission can settle by picking a number. A bound that is not stated together
with what it denies is not a bound, it is a guess.

### DECIDED 2026-12-06 — no admission cap on distinct capabilities

**The cap is rejected, and the reason is that it cannot be un-wound.** The table
is `APPEND ONLY` and a revocation is terminal, so a cap that has been reached
stays reached forever. An attacker who can get revocations written — which D8
says a stolen revoker key can do, permanently — fills the table, and from then
on **every genuine revocation is denied**, with no way to recover. The cap would
convert an unbounded-storage problem into a permanent denial-of-revocation: a
strictly worse failure, and an irreversible one.

**What the decision denies:** the operator gets no storage guarantee. Rows
remain unbounded, and that is recorded here as an open exposure rather than
closed by a number that would have made the failure mode worse. What bounds
growth in practice is the mint budget upstream — a revocation is only useful
for a capability that exists — and that budget is not this mission's to set.

**This mission's bound is no longer on the critical path of the report sink
(2026-12-06).** Mission `an-unattributed-revocation-has-no-report-sink` needed a
bound on **reports**, and it landed one that does not depend on this mission's:
the report channel bounds what a node **emits** — 64 distinct capabilities
reported individually, the rest counted — and bounding an emission costs
evidence, never a revocation. So the two bounds are independent, and no report
bound waits on an admission bound. What still waits on this mission is the cost
of the report **sweep** (`O(rows)`) and the falsifiability of G1's 30-second
convergence metric, both of which remain open here.

**2. The row is SELF-VERIFYING, so key rotation cannot invalidate a row already
written.** `RevocationEvent::attribution()` (`revocation.rs:197-219`) rebuilds
the record from the row, checks the row's key against the record's content
address, and calls `record.check()`. The signature is verified under
`revoker_pub` **carried in the row itself**, and the record's DID is the one
that key derives. **Nothing consults a current-key registry for the DID.** So
rotating the revoker's key leaves every previously written row verifying and
attributed, and the attribution still names the retired key's DID.

This is not a missing feature that a rotation path would supply. It is a
property of a row that carries its own verifying key.

**3. D8 therefore cannot be fixed inside RFC-0977's current classification, and
the mission must say so.** RFC-0977 classifies a peer's signature verification
as determinism class **A** — "a pure function of the row ... with no clock, no
lookup and no network" (`0977-the-propagation-model.md:802`, and the class-A row
at `:816`). A rotation check requires looking up the DID's **current** key,
which makes verification state-dependent and reclassifies it out of A.

**So a revoker-key rotation path is an RFC-level change to RFC-0977, not a
mission-level one**, and this mission must not promise one it cannot deliver.
What it can do is state the choice precisely: either verification stays a pure
function of the row and a stolen key's revocations are permanently valid and
permanently attributed, or verification gains a lookup and RFC-0977's
determinism guarantee changes. Both halves are real, and the second is a
breaking change to an Accepted RFC's determinism table.

### SCOPED 2026-12-06 — a rotation mechanism exists in the tree, and revocation cannot reach it

Three facts, each verified by reading the code and by an executable gate, sharpen
D8 from "there is no rotation path" to something more useful.

**1. The tree has a rotation mechanism for the keys that sign envelopes, and the
record it would need is missing.** RFC-0979's operational keys derive from the
root's private key per `(epoch, purpose)` and the DID does not move when they
rotate. The dispatcher's `check_key_binding` already refuses a **revoked**
verification method, a key that is not in the document, and an identity with no
document — that half stands.

**Corrected 2026-12-10, updated 2026-12-18 after RFC-0983's implementation
landed.** This section previously said R3's retired-epoch discipline "already has
a home: the identity's DID document retains a retired epoch as a verification
method with a `revoked_at`", and concluded that "a retired key stops being
honoured" is not a mechanism this tree lacks. At the 2026-12-10 correction no
non-test code published a verification method at all, so a retired epoch had
nowhere to be retained. RFC-0983's implementation has since landed the
root-authorized write boundary, the method-set and epoch rules, and the derived
provenance constructors; what remains absent is a non-test caller and a wire
route — `PublishMethodRequest` and `RegisterHandler::handle_publication` exist,
but no payload kind allocates a publication message and no non-test caller drives
them, and no non-test caller constructs a derived method. So a running node still
publishes no method and the record it would consult has no writer. The refusal
logic exists; the conclusion remains that what the tree lacks is the retention a
retired key would make identifiable.

**2. Revocation cannot use it, and the reason is structural rather than an
omission.** `RevocationRecord::check` requires the record's DID to be the one its
own key derives, so **the signing key must be the key that derives the identity's
canonical DID — the root key**, which RFC-0979 keeps cold and which cannot rotate
without moving the DID. No operational purpose for revocation is allocated
(`EnvelopeSign` and `KeyAgreement` only), and an operational key derives **its own**
DID, so even an allocated purpose would not satisfy the check as it stands. The
gate `an_operational_key_cannot_author_a_revocation_for_its_identity` proves both
halves: a record naming the identity and signed by an operational key does not
check out, and the operational key's DID is not the identity's.

**3. So the two options are narrower than "no rotation path", and the second one
is cheaper than it looks.**

- **Option A — verification stays a pure function of the row.** RFC-0977's class A
  is untouched. A stolen key's revocations stay permanently valid and permanently
  attributed, and the only recovery is a **new identity**, which forfeits the
  reputation anchored to the old DID. Nothing is implemented.
- **Option B — the attribution path consults the identity's key history.** The
  semantics do not need a new mechanism: **a revocation whose signing key is a
  retired method becomes `Unattributed { reason: "the signing key is retired" }`**
  — the revocation stands, no revoker is named, and RFC-0957-A2's R19 report fires.
  Terminality is preserved (nothing is resurrected, no row is removed), and the
  machinery that carries it is the machinery this session built. **What changes is
  RFC-0977's determinism table**: the attribution path gains a lookup into the DID
  document, so it leaves class A.

**What Option B would still need, so the decision is not mistaken for a plan:**
an allocated operational purpose for revocation; a change to
`RevocationRecord`'s binding rule so a record may name the identity while signing
with an operational key; a key-history source the attribution path can read; and
an RFC amendment to RFC-0977's determinism table. **None of that is a mission's to
decide, and no code should be written against it until the RFC does.**

### DECIDED 2026-12-06 — record size is bounded, and the bound is measured

**A per-row size bound exists, and it holds for rows this crate did not author.**
Every field a revocation row carries is fixed-size by the Rust types that write
it — `event_id` and `cap_root_hash` and `revoker_pub` are `[u8; 32]`, the
signature is 64 bytes — and the one field that could vary, `revoked_by_did`, is
pinned by `RevocationRecord::check`, which refuses a record whose DID is not the
one its key derives. A canonical DID is ten characters of prefix and at most 44
of base58; **the measured range over 20 000 derived keys is 53..54 characters**,
and `v002` now declares `CHECK (length(revoked_by_did) <= 54)`, so the bound is
enforced by the substrate on **every** row rather than only on the writer's own.

**The BLOB columns are deliberately not constrained, and the reason was measured
rather than assumed.** The pinned substrate cannot express a byte-length bound
on a BLOB: `length()` on a 32-byte BLOB returns **41**, and `octet_length()` does
not exist, so a `CHECK` on those columns would refuse every legitimate row. The
bound therefore lives where it can be measured — the Rust types and the DID
constraint — and the limitation is recorded in the migration's own comment.

**`ALTER TABLE ... ADD CONSTRAINT` does not parse in the pinned fork** (the
parser rejects both the named and the unnamed form), so the constraint had to be
declared in `v002`'s `CREATE TABLE`. The tree is pre-production and no database
has ever been created from that migration, so this is a clean break and not a
compatibility window; the two test fixtures that copy the DDL verbatim were
updated with it, because a fixture that claims to be the real table must stay
the real table.

### DECIDED 2026-12-06 — a per-peer rate limit is an RFC change, not a mission's

A rate is a quantity **per unit of time**, and RFC-0977 classifies the apply
path as determinism class A — a pure function of the row, with no clock, no
lookup and no network. An apply-time rate limit would put a clock in that path
and reclassify it out of A. **This is the same shape as D8's key rotation**: the
mechanism is available and the cost is a breaking change to an Accepted RFC's
determinism table, so it is not this mission's to make.

## What this mission must do

1. ~~Specify a **growth bound**~~ — **settled 2026-12-06, in three parts:** the
   record size is bounded and enforced (above, with two gates); the distinct-
   capability cap is **rejected** with its reason and what the rejection denies;
   and the per-peer rate is an RFC-level change, recorded rather than promised.
2. ~~Specify a **revoker-key rotation** path~~ — **scoped 2026-12-06, and it is
   an RFC decision rather than a mission's.** The tree already has a rotation
   mechanism for envelope-signing keys (RFC-0979's operational keys, with the
   dispatcher refusing a revoked method — though no node path publishes a method:
   a handler-level publication request exists, but no wire payload kind or
   non-test caller drives it, so nothing is retained by a running node; see the
   correction above), and revocation structurally
   cannot use it: the record's DID must be
   derived from the key it carries, which makes the revoker the **root** key. The
   two options and what Option B would need are stated above. **No code is to be
   written against Option B until an RFC makes the decision.**
3. **Discharged 2026-12-06.** D6's per-capability half is re-stated here and in
   RFC-0957-A2's D6 row, AC13 and §14: the bound is substrate-enforced, and what
   remains of D6 is growth **across** capabilities.

## Acceptance

- A growth bound exists, is enforced, and has a test that fails without it.
  **It must be an admission bound**, because `APPEND ONLY` plus RFC-0978's R12
  forbids every retention mechanism, and it must state what it denies when it
  refuses a revocation. **Partly met 2026-12-06:** the per-row size bound exists,
  is enforced by the substrate and is mutation-checked
  (`the_substrate_refuses_a_revoker_did_longer_than_the_bound`, with
  `no_canonical_revoker_did_exceeds_the_substrate_bound` pinning the constant
  above every canonical DID). **The distinct-capability cap is deliberately not
  implemented**, for the reason recorded above; the exposure stays open.
- A revoker key can be rotated, and the document states what happens to rows
  written under the retired key. **Scoped: rotation cannot invalidate rows
  already written, because verification uses the key in the row and never looks
  up a current one.** Discharging D8 therefore requires reclassifying RFC-0977's
  class-A verification, which is an RFC change and not this mission's to make.
- D6 and D8 are discharged, or re-recorded with the remaining exposure stated
  rather than assumed away.

## References

- RFC-0957-A2 §3.4 (R11a), §4 (D4, D6, D8), §13, §14
- RFC-0957-A1 — the G1 convergence metric D6 makes unfalsifiable
